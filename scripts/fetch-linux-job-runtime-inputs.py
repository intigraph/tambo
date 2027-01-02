#!/usr/bin/env python3
"""Unprivileged fetch of the fixed reviewed HTTPS inputs, verified before use."""
import argparse
import hashlib
import os
from pathlib import Path
import urllib.request

from linux_job_runtime import MAX_FILE, load_sources, need


def fetch(directory):
    need(os.geteuid() != 0, 'never download runtime inputs as root')
    pins = load_sources()
    directory.mkdir(mode=0o700)
    for name in ('python', 'shantytown'):
        row = pins[name]
        need(row['url'].startswith(('https://github.com/', 'https://codeload.github.com/')),
             'reviewed HTTPS public source required')
        digest, count = hashlib.sha256(), 0
        with urllib.request.urlopen(row['url'], timeout=90) as response, \
                (directory / (name + '.tar.gz')).open('xb') as output:
            need(response.url.startswith('https://'), 'refuse downgraded download')
            for chunk in iter(lambda: response.read(1048576), b''):
                count += len(chunk)
                need(count <= MAX_FILE, 'archive exceeds bounded download')
                digest.update(chunk)
                output.write(chunk)
        need(digest.hexdigest() == row['sha256'], 'runtime source digest mismatch; do not build')
        print(name + ': verified reviewed archive')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--directory', type=Path, required=True)
    fetch(parser.parse_args().directory)

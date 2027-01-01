#!/usr/bin/env python3
"""Build the deterministic Linux x86_64 job runtime from reviewed local archives.

No network, native execution, root build, signing or installation is performed.
The printed digests are build output, never their own review evidence.
"""
import argparse
import gzip
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import tarfile

import linux_job_runtime as policy
from linux_job_runtime import need

macos = policy.script('build-macos-job-runtime')
# Not used by the application, and a hazard or a host dependency in a root
# runtime: Tcl/Tk carries a host RUNPATH and _crypt needs the host's libcrypt.
SKIPPED_PARTS = policy.FORBIDDEN_PARTS | {'test', 'tests', 'idlelib', 'tkinter', 'turtledemo'}
SKIPPED_MODULES = re.compile(r'(?:config-3\.[0-9]+-.*|turtle\.py|crypt\.py|(?:_crypt|_tkinter)\..*\.so)')


def archive(path, expected):
    need(not path.is_symlink() and path.is_file() and macos.digest(path) == expected,
         'reviewed archive digest mismatch')
    value = tarfile.open(path, 'r:gz')
    try:
        members = value.getmembers()
        need(len(members) <= 16384 and len({m.name for m in members}) == len(members),
             'archive duplicate or unbounded inventory')
        for member in members:
            # Terminal descriptions outside the copied subtree use "+".
            need(policy.safe(member.name.rstrip('/').replace('+', '_')) and member.size <= policy.MAX_FILE
                 and (member.isfile() or member.isdir() or member.issym() or member.islnk()),
                 'unsafe archive member')
    except BaseException:
        value.close()
        raise
    return value


def standard_library(python):
    roots = {m.name.split('/')[2] for m in python.getmembers()
             if re.fullmatch(r'python/lib/python3\.[0-9]+/os\.py', m.name)}
    need(len(roots) == 1, 'one Python standard library required')
    prefix = 'python/lib/' + roots.pop() + '/'
    for member in python.getmembers():
        relative = member.name[len(prefix):]
        if member.isdir() or not member.name.startswith(prefix):
            continue
        parts = PurePosixPath(relative).parts
        if SKIPPED_PARTS & set(parts) or any(SKIPPED_MODULES.fullmatch(part) for part in parts):
            continue
        yield 'runtime/' + member.name[len('python/'):], macos.member_bytes(python, member.name)


def add_private_libraries(files, python, sources):
    """Copy shipped libraries that the selected objects need, transitively."""
    abi = sources['system_abi']['runtime']
    shipped = {m.name for m in python.getmembers() if not m.isdir()}
    todo = [raw for raw in files.values() if raw[:4] == b'\x7fELF']
    while todo:
        for library in policy.elf(todo.pop())['needed']:
            source, target = 'python/lib/' + library, 'runtime/lib/' + library
            if library in abi['libraries'] or '/' in library or target in files or source not in shipped:
                continue  # policy.closure refuses whatever stays unresolved.
            files[target] = macos.member_bytes(python, source)
            todo.append(files[target])


def collect(python, app, sources):
    files = {policy.INTERPRETER: macos.member_bytes(python, 'python/bin/python3')}
    policy.elf(files[policy.INTERPRETER])
    files.update(standard_library(python))
    add_private_libraries(files, python, sources)
    prefix = 'shantytown-' + sources['shantytown']['commit'] + '/'
    for member in app.getmembers():
        relative = member.name[len(prefix):]
        if (member.isfile() and member.name.startswith(prefix + 'shantytown/')
                and not {'__pycache__', 'tests', '.git'} & set(relative.split('/'))):
            files['runtime/app/' + relative] = macos.member_bytes(app, member.name)
    files['launcher'] = macos.member_bytes(app, prefix + 'scripts/st-job-launcher')
    files['runtime/lib/licenses/shantytown-LICENSE'] = macos.member_bytes(app, prefix + 'LICENSE')
    return files


def build(python_archive, app_archive, output, sources=None):
    need(os.geteuid() != 0, 'build as unprivileged user; never build or download as root')
    need(output.name == policy.NAME, 'output directory must be named ' + policy.NAME)
    sources = sources or policy.load_sources()
    # Verify both inputs before reading either. Never extract foreign paths.
    with archive(python_archive, sources['python']['sha256']) as python, \
            archive(app_archive, sources['shantytown']['sha256']) as app:
        files = collect(python, app, sources)
    manifest = (json.dumps({'version': 1, 'platform': 'linux',
                            'files': {name: policy.sha(raw) for name, raw in files.items()}},
                           sort_keys=True, indent=2) + '\n').encode()
    policy.check(manifest, files, sources)
    output.mkdir(mode=0o755)  # Exclusive; partial output is retained on later failure.
    for name, raw in [*sorted(files.items()), ('manifest.json', manifest)]:
        path = output / name
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open('xb') as stream:
            stream.write(raw)
        path.chmod(0o555 if name in ('launcher', policy.INTERPRETER) else 0o444)
    for path in [*output.rglob('*'), output]:
        if path.is_dir():
            path.chmod(0o555)
    return policy.sha(manifest)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--python-archive', type=Path, required=True)
    parser.add_argument('--shantytown-archive', type=Path, required=True)
    parser.add_argument('--output', type=Path, required=True)
    args = parser.parse_args()
    manifest = build(args.python_archive, args.shantytown_archive, args.output)
    target = args.output.with_name(args.output.name + '.tar.gz')
    macos.pack(args.output, target)
    # gzip bytes depend on the zlib in use; the tar stream inside does not.
    stream = hashlib.sha256()
    with gzip.open(target) as source:
        for chunk in iter(lambda: source.read(1048576), b''):
            stream.update(chunk)
    print(json.dumps({'manifest_sha256': manifest, 'archive': target.name,
                      'archive_sha256': macos.digest(target), 'tar_sha256': stream.hexdigest()}))


if __name__ == '__main__':
    main()

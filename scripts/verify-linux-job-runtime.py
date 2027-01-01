#!/usr/bin/env python3
"""Unprivileged offline verification of the Linux x86_64 job runtime inputs.

Every expected SHA256 is a required argument: take it from an independent
review or from signed provenance, never from the artifact being verified.
A pass proves bytes and policy only. Installation readiness stays UNPROVED.
"""
import argparse
import io
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys
import tarfile
import zlib

import linux_job_runtime as policy
from linux_job_runtime import need, pin
import release_candidate

PROVENANCE = ('runtime_archive_sha256', 'runtime_manifest_sha256',
              'provisioner_archive_sha256', 'provisioner_sha256')
NATIVE = '''
import sys
from pathlib import Path
runtime = Path(sys.argv[1])
assert Path(sys.prefix) == Path(sys.exec_prefix) == runtime, 'foreign prefix'
assert sys.flags.isolated and sys.flags.no_site and sys.dont_write_bytecode, 'not isolated'
assert all(Path(p).is_relative_to(runtime) for p in sys.path), 'foreign import path'
sys.path.insert(0, str(runtime / 'app'))
from shantytown import actor_identity, job_apply, job_launch, job_metadata
from shantytown.cli import build_parser
build_parser()
import _dbm, hashlib, ssl
for module in list(sys.modules.values()):
    origin = getattr(module, '__file__', None)
    assert origin is None or Path(origin).is_relative_to(runtime), 'fallback import ' + str(origin)
for line in Path('/proc/self/maps').read_text().splitlines():
    fields = line.split(None, 5)
    if len(fields) == 6 and '.so' in fields[5]:
        path = Path(fields[5])
        assert path.is_relative_to(runtime) or path.name in sys.argv[2:], 'fallback library ' + path.name
'''


def archive_members(raw):
    """Yield (member, bytes) of a pinned tar.gz without extracting it."""
    total, seen = 0, set()
    with tarfile.open(fileobj=io.BytesIO(raw), mode='r:gz') as source:
        for member in source:
            need(member.name not in seen and len(seen) < 2 * policy.MAX_FILES,
                 'archive duplicate or unbounded inventory')
            seen.add(member.name)
            need(member.isfile() or member.isdir(), 'archive link or special member refused')
            total += member.size
            need(member.size <= policy.MAX_FILE and total <= policy.MAX_TOTAL, 'archive exceeds its bounds')
            yield member, source.extractfile(member).read() if member.isfile() else None


def pinned_archive(path, expected, label):
    raw = policy.bounded(path)
    need(policy.sha(raw) == pin(expected, label), label + ' SHA256 differs')
    return raw


def split_manifest(files, expected):
    manifest = files.pop('manifest.json', None)
    need(manifest is not None and policy.sha(manifest) == pin(expected, 'manifest'), 'manifest SHA256 differs')
    return manifest


def verify_archive(path, archive_sha256, manifest_sha256, sources=None):
    files, directories = {}, set()
    for member, raw in archive_members(pinned_archive(path, archive_sha256, 'runtime archive')):
        root, _, name = member.name.partition('/')
        need(root == policy.NAME and (name or member.isdir()), 'foreign archive root')
        need(not member.mode & 0o7222 and member.uid == member.gid == 0, 'writable or foreign archive member')
        if raw is None:
            directories.add(name)
        else:
            files[name] = raw
    need(directories == policy.parents(files) | {''}, 'extra or missing archive directory')
    return policy.check(split_manifest(files, manifest_sha256), files, sources or policy.load_sources())


def verify_directory(directory, manifest_sha256, sources=None, native=False):
    need(os.geteuid() != 0, 'inspect this artifact unprivileged')
    sources = sources or policy.load_sources()
    files, directories, entries, total = {}, set(), 0, 0
    need(directory.is_dir() and not directory.is_symlink(), 'runtime directory required')
    for parent, names, members in os.walk(directory):
        for name in names + members:
            path = Path(parent) / name
            relative = path.relative_to(directory).as_posix()
            entries += 1
            need(entries <= 2 * policy.MAX_FILES, 'runtime exceeds its bounds')
            need(not path.is_symlink(), 'runtime symlink refused')
            need(not path.stat().st_mode & 0o222, 'runtime member is writable')
            if name in names:
                directories.add(relative)
            else:
                files[relative] = policy.bounded(path)
                total += len(files[relative])
                need(total <= policy.MAX_TOTAL, 'runtime exceeds its bounds')
    need(directories == policy.parents(files), 'extra runtime directory')
    manifest = policy.check(split_manifest(files, manifest_sha256), files, sources)
    if native:
        need(sys.platform == 'linux' and platform.machine() == 'x86_64', 'native Linux x86_64 host required')
        runtime = directory.resolve() / 'runtime'
        subprocess.run([str(runtime / 'bin/python3'), '-BIS', '-c', NATIVE, str(runtime),
                        *sources['system_abi']['runtime']['libraries']],
                       env={'PATH': '/usr/bin:/bin', 'LC_ALL': 'C'}, check=True, timeout=60)
    return manifest


def verify_provisioner(path, archive_sha256, provisioner_sha256, sources=None):
    """Bind a Tambo release archive and its extracted ELF by separate digests."""
    abi = (sources or policy.load_sources())['system_abi']
    need(pin(archive_sha256, 'provisioner archive') != pin(provisioner_sha256, 'provisioner'),
         'archive and extracted provisioner need separate digests')
    found = [(member, raw) for member, raw in archive_members(
        pinned_archive(path, archive_sha256, 'provisioner archive')) if member.name == 'tambo']
    need(len(found) == 1 and found[0][1] is not None and found[0][0].mode & 0o111,
         'one executable tambo member required')
    raw = found[0][1]
    need(policy.sha(raw) == provisioner_sha256, 'extracted provisioner SHA256 differs')
    item = policy.elf(raw)
    need(item['interpreter'] == abi['interpreter'], 'unreviewed ELF program interpreter')
    need(not item['rpath'] and not item['runpath'], 'provisioner has a library fallback path')
    for library in item['needed']:
        need(library in abi['provisioner']['libraries'], 'provisioner is missing dependency ' + library)
    policy.system_abi('provisioner', item, abi['provisioner'])
    return raw


def verify_provenance(statement, signature, public_key, key_sha256, runtime_archive, provisioner_archive,
                      sources=None):
    """Check a signed statement, then the actual bytes it names."""
    raw = policy.bounded(statement, policy.MAX_MANIFEST)
    value = json.loads(raw, object_pairs_hook=policy.unique)
    need(raw == release_candidate.canonical(value), 'canonical provenance bytes required')
    release_candidate.verify_detached(raw, signature, public_key, key_sha256)
    need(isinstance(value, dict) and set(value) == {
        'schema', 'platform', 'architecture', 'source_commit', 'sources_sha256', 'build', *PROVENANCE},
         'unknown or missing provenance fields')
    need(value['schema'] == 'linux-job-runtime-provenance/v1' and value['platform'] == 'linux'
         and value['architecture'] == 'x86_64', 'provenance is for another platform')
    need(isinstance(value['source_commit'], str) and re.fullmatch('[a-f0-9]{40}', value['source_commit']),
         'full source commit required')
    build = value['build']
    need(isinstance(build, dict) and set(build) == {'run_id', 'attempt'} and isinstance(build['run_id'], str)
         and re.fullmatch('[1-9][0-9]*', build['run_id']) and type(build['attempt']) is int
         and build['attempt'] > 0, 'immutable build run and attempt required')
    source_bytes = policy.SOURCES.read_bytes()
    need(policy.sha(source_bytes) == value['sources_sha256'], 'provenance names other source pins')
    verify_archive(runtime_archive, value['runtime_archive_sha256'], value['runtime_manifest_sha256'], sources)
    verify_provisioner(provisioner_archive, value['provisioner_archive_sha256'],
                       value['provisioner_sha256'], sources)
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest='command', required=True)
    p = commands.add_parser('directory', help='an unpacked runtime directory')
    p.add_argument('directory', type=Path)
    p.add_argument('--manifest-sha256', required=True)
    p.add_argument('--native', action='store_true', help='also run its interpreter and imports')
    p = commands.add_parser('archive', help='the runtime tar.gz, without extracting it')
    p.add_argument('archive', type=Path)
    p.add_argument('--archive-sha256', required=True)
    p.add_argument('--manifest-sha256', required=True)
    p = commands.add_parser('provisioner', help='a Tambo Linux release archive and its extracted ELF')
    p.add_argument('archive', type=Path)
    p.add_argument('--archive-sha256', required=True)
    p.add_argument('--provisioner-sha256', required=True)
    p.add_argument('--output', type=Path, help='write the verified ELF here; never overwrites')
    p = commands.add_parser('provenance', help='a signed statement and both archives it names')
    p.add_argument('statement', type=Path)
    p.add_argument('signature', type=Path)
    p.add_argument('public_key', type=Path)
    p.add_argument('key_sha256')
    p.add_argument('--runtime-archive', type=Path, required=True)
    p.add_argument('--provisioner-archive', type=Path, required=True)
    args = parser.parse_args()
    try:
        if args.command == 'directory':
            verify_directory(args.directory, args.manifest_sha256, native=args.native)
        elif args.command == 'archive':
            verify_archive(args.archive, args.archive_sha256, args.manifest_sha256)
        elif args.command == 'provisioner':
            raw = verify_provisioner(args.archive, args.archive_sha256, args.provisioner_sha256)
            if args.output:
                with args.output.open('xb') as output:
                    output.write(raw)
                args.output.chmod(0o555)
        else:
            verify_provenance(args.statement, args.signature, args.public_key, args.key_sha256,
                              args.runtime_archive, args.provisioner_archive)
    except (ValueError, OSError, KeyError, TypeError, EOFError, RecursionError, tarfile.TarError, zlib.error,
            subprocess.SubprocessError) as error:
        parser.exit(1, 'job runtime REFUSED: ' + str(error) + '\n')
    print('VERIFIED ' + args.command + '; installation readiness UNPROVED')


if __name__ == '__main__':
    main()

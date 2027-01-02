"""Shared offline policy for the Linux x86_64 job runtime and its provisioner.

Everything here inspects bytes. Nothing executes, installs, signs or downloads.
"""
import hashlib
import importlib.util
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import struct

ROOT = Path(__file__).resolve().parents[1]
SOURCES = ROOT / 'docs/operator-packets/linux-job-runtime/sources.json'
NAME = 'linux-x86_64-job-runtime'
MAX_FILE = 256 * 1024 * 1024
MAX_TOTAL = 1024 * 1024 * 1024
MAX_FILES = 4096
MAX_MANIFEST = 1024 * 1024
SHEBANG = b'#!/opt/shantytown-job-launcher/bin/python3 -BIS\n'
INTERPRETER = 'runtime/bin/python3'
APPLICATION = 'runtime/app/shantytown/'
REQUIRED = {'launcher', INTERPRETER} | {
    APPLICATION + name + '.py'
    for name in ('__init__', 'actor_identity', 'job_apply', 'job_launch', 'job_metadata')}
# Import hooks, bytecode and bundled installers never belong in a root runtime.
FORBIDDEN_PARTS = {'site-packages', '__pycache__', 'ensurepip'}


def need(condition, message):
    if not condition:
        raise ValueError(message)


def script(name):
    """Load a sibling whose file name is not an importable module name."""
    spec = importlib.util.spec_from_file_location(name.replace('-', '_'), ROOT / 'scripts' / (name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def sha(raw):
    return hashlib.sha256(raw).hexdigest()


def pin(value, label):
    need(isinstance(value, str) and re.fullmatch('[a-f0-9]{64}', value),
         'explicit reviewed ' + label + ' SHA256 required')
    return value


def unique(pairs):
    value = {}
    for key, item in pairs:
        need(key not in value, 'duplicate JSON key')
        value[key] = item
    return value


def bounded(path, limit=MAX_FILE):
    """Read one regular file without following a link or passing the bound."""
    descriptor = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)
    with os.fdopen(descriptor, 'rb') as source:
        need(stat.S_ISREG(os.fstat(source.fileno()).st_mode), 'regular input file required')
        raw = source.read(limit + 1)
    need(len(raw) <= limit, 'input exceeds its bound')
    return raw


def elf(raw):
    """Return the loader inputs of one little-endian ELF64 x86_64 object."""
    try:
        return _elf(raw)
    except (struct.error, IndexError, UnicodeDecodeError):
        raise ValueError('truncated or malformed ELF') from None


def _elf(raw):
    need(raw[:4] == b'\x7fELF', 'native x86_64 ELF required')
    header = struct.unpack_from('<16sHHIQQQIHHHHHH', raw)
    need(raw[4:7] == b'\x02\x01\x01' and header[1] in (2, 3) and header[2] == 62,
         'native x86_64 ELF required')
    offset, size, count = header[5], header[9], header[10]
    need(size == 56 and 0 < count <= 64, 'malformed ELF program headers')
    segments = [struct.unpack_from('<IIQQQQQQ', raw, offset + i * size) for i in range(count)]

    def cut(start, length):
        need(start + length <= len(raw), 'truncated or malformed ELF')
        return raw[start:start + length]

    def at(address):
        for kind, _, position, virtual, _, length, _, _ in segments:
            if kind == 1 and virtual <= address < virtual + length:
                return position + address - virtual
        raise ValueError('ELF table outside its loaded file bytes')

    interpreters = [cut(s[2], s[5]) for s in segments if s[0] == 3]
    dynamics = [cut(s[2], s[5]) for s in segments if s[0] == 2]
    need(len(interpreters) <= 1 and len(dynamics) == 1, 'one dynamic ELF table required')
    tags = []
    for tag, value in struct.iter_unpack('<QQ', dynamics[0][:len(dynamics[0]) // 16 * 16]):
        if tag == 0:
            break
        tags.append((tag, value))
    single = dict(tags)
    # DT_AUDIT, DT_DEPAUDIT, DT_AUXILIARY and DT_FILTER load further objects.
    need(not {0x6ffffefc, 0x6ffffefb, 0x7ffffffd, 0x7fffffff} & set(single),
         'ELF auxiliary loader input refused')
    strings = cut(at(single[5]), single[10]) if 5 in single and 10 in single else b''

    def text(position):
        need(position < len(strings) and b'\0' in strings[position:], 'malformed ELF string')
        return strings[position:strings.index(b'\0', position)].decode('ascii')

    versions = set()
    if 0x6ffffffe in single:
        position = at(single[0x6ffffffe])
        need(single.get(0x6fffffff, 0) <= 256, 'unbounded ELF version table')
        for _ in range(single.get(0x6fffffff, 0)):
            _, entries, library, first, following = struct.unpack_from('<HHIII', raw, position)
            need(entries <= 1024, 'unbounded ELF version table')
            entry = position + first
            for _ in range(entries):
                _, flags, _, name, step = struct.unpack_from('<IHHII', raw, entry)
                if not flags & 2:  # VER_FLG_WEAK: the loader tolerates its absence.
                    versions.add((text(library), text(name)))
                entry += step
            position += following

    def paths(tag):
        return [part for t, v in tags if t == tag for part in text(v).split(':')]
    return {'interpreter': interpreters[0].rstrip(b'\0').decode('ascii') if interpreters else None,
            'needed': [text(v) for t, v in tags if t == 1],
            'rpath': paths(15), 'runpath': paths(29), 'versions': versions}


def glibc(value):
    found = re.fullmatch(r'(?:GLIBC_)?([0-9]+(?:\.[0-9]+)+)', value)
    need(found, 'unsupported glibc interface ' + value)
    return tuple(map(int, found[1].split('.')))


def system_abi(name, item, abi):
    for library, version in sorted(item['versions']):
        if library in abi['libraries'] and version.startswith('GLIBC_'):
            need(glibc(version) <= glibc(abi['glibc_max']),
                 name + ' needs a newer host glibc than reviewed: ' + version)


def search(name, entries):
    """Resolve $ORIGIN loader paths inside the artifact; refuse any host path."""
    result = []
    for entry in entries:
        need(entry == '$ORIGIN' or entry.startswith('$ORIGIN/'), name + ' has a host library fallback path')
        parts = list(PurePosixPath(name).parent.parts)
        for part in entry.split('/')[1:]:
            if part == '..':
                need(len(parts) > 1, name + ' library path escapes the private runtime')
                parts.pop()
            elif part not in ('', '.'):
                parts.append(part)
        result.append('/'.join(parts))
    return result


def closure(files, abi, interpreter):
    """Every ELF dependency is private or on the reviewed host ABI list."""
    objects = {}
    for name, raw in files.items():
        if name == INTERPRETER or '.so' in PurePosixPath(name).name or raw[:4] == b'\x7fELF':
            try:
                objects[name] = elf(raw)
            except ValueError as error:
                raise ValueError(name + ': ' + str(error)) from None
    program = objects[INTERPRETER]
    need(program['interpreter'] == interpreter, 'unreviewed ELF program interpreter')
    for name, item in objects.items():
        # glibc order: an object with RUNPATH ignores every RPATH, else its own
        # RPATH and then the RPATH of the main program apply.
        own = search(name, item['rpath'] + item['runpath'])
        directories = search(name, item['runpath']) if item['runpath'] else (
            own + search(INTERPRETER, program['rpath']))
        system_abi(name, item, abi)
        for library in item['needed']:
            private = [d + '/' + library for d in directories if d + '/' + library in files]
            if library in abi['libraries']:
                need(not private, 'private copy shadows host ABI library ' + library)
            else:
                need('/' not in library and private, name + ' is missing dependency ' + library)
    return objects


def safe(name):
    return bool(re.fullmatch('[A-Za-z0-9/._-]+', name)) and all(
        part not in ('', '.', '..') for part in name.split('/'))


def parents(names):
    return {str(p) for name in names for p in PurePosixPath(name).parents if str(p) != '.'}


def check(manifest_raw, files, sources):
    """Full content policy for a runtime, given its manifest and member bytes."""
    need(len(manifest_raw) <= MAX_MANIFEST, 'manifest exceeds its bound')
    manifest = json.loads(manifest_raw, object_pairs_hook=unique)
    need(isinstance(manifest, dict) and set(manifest) == {'version', 'platform', 'files'}
         and type(manifest['version']) is int and manifest['version'] == 1
         and isinstance(manifest['files'], dict), 'runtime manifest v1 required')
    need(manifest['platform'] == 'linux', 'runtime is for another platform')
    need(set(files) == set(manifest['files']), 'runtime differs from its exact manifest inventory')
    need(len(files) <= MAX_FILES and sum(map(len, files.values())) <= MAX_TOTAL
         and all(len(raw) <= MAX_FILE for raw in files.values()), 'runtime exceeds its bounds')
    for name, expected in manifest['files'].items():
        need(safe(name) and (name in ('launcher', INTERPRETER)
                             or name.startswith((APPLICATION, 'runtime/lib/'))), 'unscoped runtime member')
        need(not FORBIDDEN_PARTS & set(name.split('/')) and not name.endswith(('.pth', '.pyc')),
             'import hook or bytecode refused')
        need(sha(files[name]) == pin(expected, 'member'), 'runtime member digest differs: ' + name)
    missing = REQUIRED - set(files)
    need(not missing, 'incomplete runtime: ' + ', '.join(sorted(missing)))
    libraries = [m for m in (re.fullmatch(r'(runtime/lib/python3\.([0-9]+))/os\.py', n) for n in files) if m]
    need(len(libraries) == 1 and int(libraries[0][2]) >= 11
         and libraries[0][1] + '/encodings/__init__.py' in files,
         'one private Python >=3.11 standard library with encodings required')
    need(files['launcher'].startswith(SHEBANG), 'launcher must use the fixed private interpreter; no fallback')
    closure(files, sources['system_abi']['runtime'], sources['system_abi']['interpreter'])
    return manifest


def load_sources():
    return json.loads(SOURCES.read_text(), object_pairs_hook=unique)

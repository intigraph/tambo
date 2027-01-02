#!/usr/bin/env python3
"""Offline controls with synthetic inert ELF bytes; nothing foreign is executed."""
import hashlib
import io
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import tarfile
import tempfile
import unittest
from unittest.mock import patch

import linux_job_runtime as policy
import release_candidate

builder = policy.script('build-linux-job-runtime')
verifier = policy.script('verify-linux-job-runtime')
LOADER = '/lib64/ld-linux-x86-64.so.2'
LAUNCHER = policy.SHEBANG + b'# synthetic fixture\n'
STDLIB = 'python/lib/python3.12/'
APP = 'shantytown-abc/'
DBM = STDLIB + 'lib-dynload/_dbm.cpython-312-x86_64-linux-gnu.so'


def elf(needed=('libc.so.6',), interpreter=None, rpath=None, runpath=None, versions=(), machine=62, extra=()):
    """Minimal loadable-looking ELF64: one PT_LOAD, one PT_DYNAMIC, no code."""
    strings = b'\0'

    def add(value):
        nonlocal strings
        strings += value.encode() + b'\0'
        return len(strings) - len(value) - 1
    tags = [(1, add(name)) for name in needed]
    tags += [(tag, add(value)) for tag, value in ((15, rpath), (29, runpath)) if value is not None]
    tags += [(tag, add('audit.so')) for tag in extra]
    table = b''
    for index, (library, version, flags) in enumerate(versions):
        last = index == len(versions) - 1
        table += struct.pack('<HHIII', 1, 1, add(library), 16, 0 if last else 32)
        table += struct.pack('<IHHII', 0, flags, 2, add(version), 0)
    count = 3 if interpreter else 2
    base = 64 + 56 * count
    program = interpreter.encode() + b'\0' if interpreter else b''
    at_strings = base + len(program)
    at_table = at_strings + len(strings)
    at_dynamic = at_table + len(table)
    tags += [(5, at_strings), (10, len(strings))]
    if versions:
        tags += [(0x6ffffffe, at_table), (0x6fffffff, len(versions))]
    dynamic = b''.join(struct.pack('<QQ', *tag) for tag in [*tags, (0, 0)])
    size = at_dynamic + len(dynamic)
    segments = [(1, 0, size), (2, at_dynamic, len(dynamic))]
    if interpreter:
        segments.append((3, base, len(program)))
    header = struct.pack('<16sHHIQQQIHHHHHH', b'\x7fELF\x02\x01\x01', 3, machine, 1, 0, 64, 0, 0, 64, 56, count, 0, 0, 0)
    return header + b''.join(struct.pack('<IIQQQQQQ', kind, 4, start, start, start, length, length, 8)
                             for kind, start, length in segments) + program + strings + table + dynamic


PYTHON = elf(('libc.so.6', 'libm.so.6'), LOADER, rpath='$ORIGIN/../lib', versions=[('libc.so.6', 'GLIBC_2.17', 0)])
TAMBO = elf(('libc.so.6', 'libgcc_s.so.1'), LOADER,
            versions=[('libc.so.6', 'GLIBC_2.34', 0), ('libc.so.6', 'GLIBC_2.39', 2)])


def tar(path, files, links=None):
    with tarfile.open(path, 'w:gz') as value:
        for name, raw in files.items():
            member = tarfile.TarInfo(name)
            member.size, member.mode = len(raw), 0o755
            value.addfile(member, io.BytesIO(raw))
        for name, target in (links or {}).items():
            member = tarfile.TarInfo(name)
            member.type, member.linkname = tarfile.SYMTYPE, target
            value.addfile(member)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


class Case(unittest.TestCase):
    def setUp(self):
        private = tempfile.TemporaryDirectory()
        self.root = Path(private.name)
        self.addCleanup(private.cleanup)
        self.addCleanup(self.writable)
        self.python, self.app = self.root / 'python.tar.gz', self.root / 'app.tar.gz'
        self.links = {'python/bin/python3': 'python3.12'}
        self.python_files = {'python/bin/python3.12': PYTHON, STDLIB + 'os.py': b'#os',
                             STDLIB + 'encodings/__init__.py': b'#encodings', DBM: elf(),
                             STDLIB + 'site-packages/evil.pth': b'import evil',
                             STDLIB + '__pycache__/os.pyc': b'bytecode',
                             STDLIB + 'lib-dynload/_tkinter.x.so': elf(('libtcl.so',), runpath='/tools/lib'),
                             'python/share/terminfo/a/aaa+dec': b'terminal'}
        self.app_files = {APP + 'shantytown/' + name + '.py': b'# public fixture' for name in
                          ('__init__', 'actor_identity', 'job_apply', 'job_launch', 'job_metadata')}
        self.app_files.update({APP + 'scripts/st-job-launcher': LAUNCHER, APP + 'LICENSE': b'license'})
        self.abi = policy.load_sources()['system_abi']
        self.count = 0

    def writable(self):
        for path in self.root.rglob('*'):
            if path.is_dir() and not path.is_symlink():
                path.chmod(0o755)

    def build(self):
        """Pin the current fixture inputs and build them in a fresh folder."""
        tar(self.python, self.python_files, self.links)
        tar(self.app, self.app_files)
        self.sources = {'python': {'sha256': digest(self.python)}, 'system_abi': self.abi,
                        'shantytown': {'sha256': digest(self.app), 'commit': 'abc'}}
        self.count += 1
        self.output = self.root / str(self.count) / policy.NAME
        self.output.parent.mkdir()
        self.manifest = builder.build(self.python, self.app, self.output, self.sources)
        return self.output

    def refuse(self, message, call, *args, **kwargs):
        with self.assertRaisesRegex(ValueError, message):
            call(*args, **kwargs)

    def refuse_build(self, message):
        self.refuse(message, self.build)
        self.assertFalse(self.output.exists())

    def pack(self):
        archive = self.output.with_name(policy.NAME + '.tar.gz')
        builder.macos.pack(self.output, archive)
        return archive

    def check(self, pin=None):
        for path in [*self.output.rglob('*'), self.output]:
            if path.is_dir():
                path.chmod(0o555)
        try:
            return verifier.verify_directory(self.output, pin or self.manifest, self.sources)
        finally:
            self.writable()  # The next fixture edit needs its directories.


class BuildTests(Case):
    def test_deterministic_complete_regular_inventory(self):
        first, pin = self.build(), self.manifest
        one = self.pack()
        self.build()
        two = self.pack()
        self.assertEqual(pin, self.manifest)
        self.assertEqual(one.read_bytes(), two.read_bytes())
        self.assertFalse(any(p.is_symlink() or p.stat().st_mode & 0o222 for p in first.rglob('*')))
        names = set(self.check()['files'])
        self.assertLessEqual(policy.REQUIRED, names)
        self.assertEqual((first / policy.INTERPRETER).read_bytes(), PYTHON)
        self.assertFalse([n for n in names if 'site-packages' in n or 'pycache' in n or 'tkinter' in n])
        verifier.verify_archive(two, digest(two), pin, self.sources)

    def test_shipped_private_library_is_copied_transitively(self):
        self.python_files.update({DBM: elf(('libone.so',)), 'python/lib/libone.so': elf(('libtwo.so',)),
                                  'python/lib/libtwo.so': elf()})
        self.build()
        self.assertTrue({'runtime/lib/libone.so', 'runtime/lib/libtwo.so'} <= set(self.check()['files']))

    def test_missing_dependency_refuses(self):
        for change in ({DBM: elf(('libabsent.so.1',))},
                       {DBM: elf(('libone.so',)), 'python/lib/libone.so': elf(('libabsent.so.1',))},
                       {'python/bin/python3.12': elf(('libabsent.so.1',), LOADER)}):
            with self.subTest(change=list(change)):
                with patch.dict(self.python_files, change):
                    self.refuse_build('missing dependency libabsent.so.1')

    def test_missing_application_or_library_member_refuses(self):
        for files, name in [(self.app_files, APP + 'shantytown/' + n + '.py') for n in
                            ('actor_identity', 'job_apply', 'job_launch', 'job_metadata')] + [
                                (self.python_files, STDLIB + 'encodings/__init__.py'),
                                (self.python_files, STDLIB + 'os.py')]:
            with self.subTest(name=name), patch.dict(files):
                del files[name]
                self.refuse_build('incomplete runtime|standard library')

    def test_old_python_refuses(self):
        self.python_files = {n.replace('3.12', '3.10'): raw for n, raw in self.python_files.items()}
        self.links = {'python/bin/python3': 'python3.10'}
        self.refuse_build('Python >=3.11')

    def test_wrong_platform_interpreter_refuses(self):
        macho = struct.pack('<II', 0xfeedfacf, 0x0100000c) + b'synthetic'
        for raw in (macho, elf(interpreter=LOADER, machine=183), b'#!/bin/sh\nexec python3', PYTHON[:200], b''):
            with self.subTest(raw=raw[:8]), patch.dict(self.python_files, {'python/bin/python3.12': raw}):
                self.refuse_build('ELF')
        with patch.dict(self.python_files, {DBM: macho}):
            self.refuse_build('native x86_64 ELF')
        with patch.dict(self.python_files, {'python/bin/python3.12': elf(interpreter='/lib/ld-musl-x86_64.so.1')}):
            self.refuse_build('program interpreter')

    def test_library_fallback_refuses(self):
        for raw, message in [(elf(runpath='/usr/lib'), 'host library fallback'),
                             (elf(rpath=''), 'host library fallback'),
                             (elf(rpath='$ORIGIN/../../../../../usr/lib'), 'escapes'),
                             (elf(extra=(0x6ffffefc,)), 'auxiliary loader'),
                             (elf(('/usr/lib/libx.so',)), 'missing dependency'),
                             (elf(versions=[('libc.so.6', 'GLIBC_2.38', 0)]), 'newer host glibc'),
                             (elf(versions=[('libc.so.6', 'GLIBC_PRIVATE', 0)]), 'unsupported glibc')]:
            with self.subTest(message=message), patch.dict(self.python_files, {DBM: raw}):
                self.refuse_build(message)

    def test_launcher_fallback_interpreter_refuses(self):
        for line in (b'#!/usr/bin/env python3\n', b'#!/usr/bin/python3 -BIS\n',
                     b'#!/opt/shantytown-job-launcher/bin/python3\n'):
            with patch.dict(self.app_files, {APP + 'scripts/st-job-launcher': line}):
                self.refuse_build('fixed private interpreter')

    def test_altered_or_linked_input_refuses_before_output(self):
        self.build()
        target = self.root / 'new' / policy.NAME
        target.parent.mkdir()
        self.app.write_bytes(self.app.read_bytes() + b'x')
        self.refuse('digest mismatch', builder.build, self.python, self.app, target, self.sources)
        linked = self.root / 'linked.tar.gz'
        linked.symlink_to(self.python)
        self.refuse('digest mismatch', builder.build, linked, self.app, target, self.sources)
        self.assertFalse(target.exists())

    def test_archive_traversal_and_link_escape_refuse(self):
        with patch.dict(self.python_files, {STDLIB + '../../../escape': b'foreign'}):
            self.refuse_build('unsafe archive member')
        with patch.dict(self.links, {STDLIB + 'evil.py': '../../../../outside'}):
            self.refuse_build('escaping archive link')

    def test_root_and_occupied_output_refuse(self):
        with patch.object(builder.os, 'geteuid', return_value=0):
            self.refuse('unprivileged', self.build)
        self.build()
        with self.assertRaises(FileExistsError):
            builder.build(self.python, self.app, self.output, self.sources)
        self.check()


class RuntimeVerificationTests(Case):
    def setUp(self):
        super().setUp()
        self.build()

    def change(self, name, raw):
        path = self.output / name
        self.writable()
        if path.exists():
            path.chmod(0o644)
        path.write_bytes(raw)
        path.chmod(0o444)

    def rewrite(self, **changes):
        """Re-pin a changed manifest: policy must hold beyond the digest."""
        value = json.loads((self.output / 'manifest.json').read_text())
        value.update(changes)
        self.change('manifest.json', json.dumps(value).encode())
        return digest(self.output / 'manifest.json')

    def test_mismatched_or_malformed_manifest_pin_refuses(self):
        self.check()
        self.refuse('manifest SHA256 differs', self.check, '0' * 64)
        self.refuse('explicit reviewed', self.check, 'latest')

    def test_altered_extra_missing_and_linked_members_refuse(self):
        name = 'runtime/app/shantytown/job_apply.py'
        self.change(name, b'# altered')
        self.refuse('member digest differs: ' + name, self.check)
        (self.output / name).unlink()
        self.refuse('exact manifest inventory', self.check)
        (self.output / name).symlink_to('/dev/null')
        self.refuse('symlink', self.check)
        (self.output / name).unlink()
        self.change(name, b'# public fixture')
        self.check()
        (self.output / 'runtime/lib/extra').mkdir(mode=0o555)
        self.refuse('extra runtime directory', self.check)
        (self.output / 'runtime/lib/extra').rmdir()
        self.change('runtime/lib/extra.py', b'')
        self.refuse('exact manifest inventory', self.check)

    def test_writable_member_refuses(self):
        (self.output / 'launcher').chmod(0o755)
        self.refuse('writable', self.check)

    def test_wrong_platform_version_and_field_refuse_with_matching_pin(self):
        for changes in ({'platform': 'macos'}, {'platform': 'linux2'}):
            self.refuse('another platform', self.check, self.rewrite(**changes))
        for changes in ({'platform': 'linux', 'version': True}, {'version': 2}, {'version': 1, 'extra': 1}):
            self.refuse('manifest v1', self.check, self.rewrite(**changes))

    def test_duplicate_manifest_key_refuses(self):
        raw = (self.output / 'manifest.json').read_bytes()
        self.change('manifest.json', raw.replace(b'{', b'{"platform": "linux",', 1))
        self.refuse('duplicate JSON key', self.check, digest(self.output / 'manifest.json'))

    def test_unscoped_and_import_hook_members_refuse_with_matching_pin(self):
        for name, message in [('runtime/bin/sh', 'unscoped'), ('runtime/app/other.py', 'unscoped'),
                              ('runtime/lib/x.pth', 'import hook')]:
            files = json.loads((self.output / 'manifest.json').read_text())['files']
            self.change(name, b'x')
            self.refuse(message, self.check, self.rewrite(files={**files, name: policy.sha(b'x')}))
            self.writable()
            (self.output / name).unlink()
            self.rewrite(files=files)

    def test_private_copy_of_host_library_refuses(self):
        files = json.loads((self.output / 'manifest.json').read_text())['files']
        self.change('runtime/lib/libc.so.6', elf(()))
        self.refuse('shadows host ABI', self.check,
                    self.rewrite(files={**files, 'runtime/lib/libc.so.6': policy.sha(elf(()))}))

    def test_oversized_inputs_refuse(self):
        archive = self.pack()
        pin = digest(archive)
        for name, value in (('MAX_TOTAL', 64), ('MAX_FILES', 2), ('MAX_FILE', 64)):
            with self.subTest(name=name), patch.object(policy, name, value):
                self.refuse('bound', self.check)
                self.refuse('bound', verifier.verify_archive, archive, pin, self.manifest, self.sources)
        with patch.object(policy, 'MAX_MANIFEST', 64):
            self.refuse('bound', self.check)

    def test_archive_digest_links_duplicates_and_truncation_refuse(self):
        archive = self.pack()
        pin = digest(archive)
        verify = verifier.verify_archive
        verify(archive, pin, self.manifest, self.sources)
        self.refuse('runtime archive SHA256 differs', verify, archive, '0' * 64, self.manifest, self.sources)
        self.refuse('manifest SHA256 differs', verify, archive, pin, pin, self.sources)
        for name, files, links in [('link', {}, {policy.NAME + '/launcher': '/bin/sh'}), ('root', {'x/launcher': b''}, {})]:
            tar(self.root / name, files, links)
            self.refuse('link or special|foreign archive root', verify, self.root / name,
                        digest(self.root / name), self.manifest, self.sources)
        with tarfile.open(self.root / 'twice', 'w:gz') as value:
            member = tarfile.TarInfo(policy.NAME + '/launcher')
            member.mode = 0o444
            value.addfile(member)
            value.addfile(member)
        self.refuse('duplicate', verify, self.root / 'twice', digest(self.root / 'twice'),
                    self.manifest, self.sources)
        short = self.root / 'short'
        short.write_bytes(archive.read_bytes()[:-400])
        with self.assertRaises((ValueError, EOFError, tarfile.TarError)):
            verify(short, digest(short), self.manifest, self.sources)

    def test_native_check_refuses_foreign_host_and_root(self):
        with patch.object(verifier.platform, 'machine', return_value='arm64'):
            self.refuse('native Linux x86_64', verifier.verify_directory, self.output, self.manifest,
                        self.sources, native=True)
        with patch.object(verifier.os, 'geteuid', return_value=0):
            self.refuse('unprivileged', self.check)


class ProvisionerTests(Case):
    def verify(self, raw=TAMBO, archive_pin=None, pin=None, files=None, links=None):
        self.release = self.root / 'tambo.tar.gz'
        tar(self.release, {'tambo': raw, 'other': b'other'} if files is None else files, links)
        return verifier.verify_provisioner(self.release, archive_pin or digest(self.release),
                                           pin or policy.sha(raw), {'system_abi': self.abi})

    def test_archive_and_extracted_digests_bind_separately(self):
        self.assertEqual(self.verify(), TAMBO)
        self.refuse('provisioner archive SHA256 differs', self.verify, archive_pin='0' * 64)
        self.refuse('extracted provisioner SHA256 differs', self.verify, pin='0' * 64)
        self.refuse('separate digests', self.verify, archive_pin='0' * 64, pin='0' * 64)
        self.refuse('explicit reviewed', self.verify, pin='unknown')
        # A matching ELF in a changed archive, and the reverse, both refuse.
        pin = digest(self.release)
        self.refuse('provisioner archive SHA256 differs', self.verify, archive_pin=pin,
                    files={'tambo': TAMBO, 'other': b'altered'})

    def test_missing_linked_or_wrong_platform_provisioner_refuses(self):
        self.refuse('one executable tambo', self.verify, files={'other': TAMBO})
        self.refuse('link or special', self.verify, files={}, links={'tambo': '/usr/bin/tambo'})
        for raw, message in [(struct.pack('<II', 0xfeedfacf, 0x0100000c), 'x86_64 ELF'),
                             (elf(interpreter=LOADER, machine=183), 'x86_64 ELF'),
                             (elf(interpreter='/lib/ld-musl-x86_64.so.1'), 'program interpreter'),
                             (elf(('libssl.so.3',), LOADER), 'missing dependency libssl.so.3'),
                             (elf(interpreter=LOADER, runpath='$ORIGIN'), 'fallback path'),
                             (elf(interpreter=LOADER, versions=[('libc.so.6', 'GLIBC_2.39', 0)]), 'newer host glibc')]:
            with self.subTest(message=message):
                self.refuse(message, self.verify, raw)


@unittest.skipUnless(shutil.which('openssl'), 'openssl required')
class ProvenanceTests(Case):
    def setUp(self):
        super().setUp()
        self.build()
        self.runtime, self.release = self.pack(), self.root / 'tambo.tar.gz'
        tar(self.release, {'tambo': TAMBO, 'other': b'other'})
        # Throwaway fixture key; never a publisher identity.
        self.key, self.public = self.root / 'key.pem', self.root / 'public.pem'
        for command in (['genpkey', '-algorithm', 'ED25519', '-out', self.key],
                        ['pkey', '-in', self.key, '-pubout', '-out', self.public]):
            subprocess.run(['openssl', *map(str, command)], check=True, capture_output=True)
        self.value = {'schema': 'linux-job-runtime-provenance/v1', 'platform': 'linux', 'architecture': 'x86_64',
                      'source_commit': 'a' * 40, 'sources_sha256': digest(policy.SOURCES),
                      'build': {'run_id': '1', 'attempt': 1},
                      'runtime_archive_sha256': digest(self.runtime), 'runtime_manifest_sha256': self.manifest,
                      'provisioner_archive_sha256': digest(self.release), 'provisioner_sha256': policy.sha(TAMBO)}

    def verify(self, raw=None, key_pin=None, sign=True, **changes):
        statement, signature = self.root / 'statement.json', self.root / 'statement.sig'
        raw = raw or release_candidate.canonical({**self.value, **changes})
        statement.write_bytes(raw)
        if sign:
            subprocess.run(['openssl', 'pkeyutl', '-sign', '-inkey', str(self.key), '-rawin', '-in',
                            str(statement), '-out', str(signature)], check=True, capture_output=True)
        return verifier.verify_provenance(statement, signature, self.public, key_pin or digest(self.public),
                                          self.runtime, self.release, self.sources)

    def test_signed_statement_binds_every_digest(self):
        self.verify()
        self.refuse('signature verification refused', self.verify, sign=False, source_commit='b' * 40)
        self.refuse('untrusted signing identity', self.verify, key_pin='0' * 64)
        for field, message in [('runtime_archive_sha256', 'runtime archive SHA256'),
                               ('runtime_manifest_sha256', 'manifest SHA256'),
                               ('provisioner_archive_sha256', 'provisioner archive SHA256'),
                               ('provisioner_sha256', 'extracted provisioner SHA256'),
                               ('sources_sha256', 'other source pins')]:
            self.refuse(message, self.verify, **{field: '0' * 64})

    def test_signed_but_malformed_statement_refuses(self):
        for changes, message in [({'platform': 'macos'}, 'another platform'),
                                 ({'architecture': 'aarch64'}, 'another platform'),
                                 ({'source_commit': 'main'}, 'full source commit'),
                                 ({'build': {'run_id': '1', 'attempt': True}}, 'build run'),
                                 ({'verified': True}, 'unknown or missing')]:
            self.refuse(message, self.verify, **changes)
        self.refuse('canonical', self.verify, raw=json.dumps(self.value, indent=1).encode())


@unittest.skipUnless(shutil.which('sha256sum'), 'sha256sum required')
class ReleaseInventoryTests(Case):
    def gate(self, **environment):
        return subprocess.run(['sh', str(policy.ROOT / 'scripts/check-release-assets.sh'), 'v1.0.0', 'dist'],
                              cwd=self.root, capture_output=True, text=True,
                              env={'PATH': os.environ['PATH'], **environment})

    def sidecar(self, path):
        path.with_name(path.name + '.sha256').write_text(digest(path) + '  ' + path.name + '\n')

    def test_linux_runtime_needs_reviewed_pins(self):
        dist = self.root / 'dist'
        dist.mkdir()
        (self.root / 'Cargo.toml').write_text('version = "1.0.0"\n')
        release = dist / 'tambo-v1.0.0-x86_64-unknown-linux-gnu.tar.gz'
        tar(release, {'tambo': TAMBO, 'caboodle': TAMBO})
        self.sidecar(release)
        # Existing releases carry no Linux runtime and stay accepted.
        self.assertEqual(self.gate().returncode, 0)
        refused = self.gate(TAMBO_EXPECT_LINUX_JOB_RUNTIME='1')
        self.assertNotEqual(refused.returncode, 0)
        # An asset nobody reviewed refuses even when nobody asked for it.
        runtime = dist / (policy.NAME + '.tar.gz')
        tar(runtime, {policy.NAME + '/launcher': LAUNCHER})
        self.sidecar(runtime)
        refused = self.gate()
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('no independently reviewed Linux job runtime pins', refused.stderr)
        pins = self.root / 'docs/operator-packets/linux-job-runtime/artifact.json'
        pins.parent.mkdir(parents=True)
        pins.write_text(json.dumps({'archive_sha256': '0' * 64, 'manifest_sha256': '0' * 64}))
        refused = self.gate()
        self.assertNotEqual(refused.returncode, 0)
        self.assertIn('runtime archive SHA256 differs', refused.stderr)


if __name__ == '__main__':
    unittest.main()

# Linux x86_64 job runtime

This is source for a deterministic Linux x86_64 build of the
[job runtime](job-runtime.md), and for checking it together with the Tambo
executable that installs it. It contains no reviewed output digest. Nothing here
signs, uploads, publishes or installs anything, and the macOS runtime is unchanged.

## Contents

`docs/operator-packets/linux-job-runtime/sources.json` pins every input by SHA256:
a standalone CPython 3.12 build and one exact Shantytown commit archive. The
artifact directory is always named `linux-x86_64-job-runtime`. It has a
`manifest.json` (version 1, platform `linux`) and these members:

- `launcher`, whose first line names the fixed private interpreter with `-BIS`;
- `runtime/bin/python3`, a native ELF and not a link, script or virtualenv;
- `runtime/lib/python3.12`, the standard library with `encodings`;
- `runtime/app/shantytown`, the whole application, which must include
  `job_launch`, `job_metadata`, `job_apply` and `actor_identity`;
- licenses.

Left out on purpose: `site-packages`, `ensurepip`, bytecode, tests, C build files,
`crypt` (it needs a host library outside glibc) and Tcl/Tk with its Python
modules (its libraries carry a host search path).

Two limits follow from this content:

- There are no third-party packages, as on macOS. Shantytown's signing-broker
  client needs `cryptography` and cannot run on this interpreter. The launcher
  modules do not import it.
- `sd` is not included. The manifest format allows it, but this artifact does not
  need it, and the verifier refuses any `runtime/bin` member except `python3`.

## Library closure

The builder and the verifier read the ELF tables themselves and run nothing. Each
dependency of each ELF member must be a member of the artifact, found through an
`$ORIGIN` path that stays inside it, or a library on the short host list in
`sources.json`. That list is the glibc family and its loader, which cannot be
private because the kernel opens the loader by absolute path. `glibc_max` is the
newest glibc version that a member may require. Weak version references do not
count, because the loader accepts their absence.

## Build and verify

```sh
python3 scripts/fetch-linux-job-runtime-inputs.py --directory INPUTS
python3 scripts/build-linux-job-runtime.py \
  --python-archive INPUTS/python.tar.gz \
  --shantytown-archive INPUTS/shantytown.tar.gz \
  --output linux-x86_64-job-runtime
python3 scripts/verify-linux-job-runtime.py archive linux-x86_64-job-runtime.tar.gz \
  --archive-sha256 ARCHIVE_SHA256 --manifest-sha256 MANIFEST_SHA256
python3 scripts/verify-linux-job-runtime.py directory linux-x86_64-job-runtime \
  --manifest-sha256 MANIFEST_SHA256 --native
```

`--native` also runs the private interpreter unprivileged, on Linux x86_64 only. It
proves that the prefix, every imported module and every loaded library are private
or on the host list. It does not prove an installation.

The manifest digest and the tar stream (`tar_sha256`) depend only on the pinned
inputs and this source. The compressed archive also depends on the zlib that
wrote it. If two builders agree on `tar_sha256` but not on `archive_sha256`, the
content is the same and only the compression differs. CI builds twice and compares.

## Provisioner

The provisioner is the `tambo` member of the normal
`tambo-vVERSION-x86_64-unknown-linux-gnu.tar.gz` release archive. Two SHA256s bind it:

| Digest | Binds |
| --- | --- |
| `provisioner_archive_sha256` | the published `.tar.gz` |
| `provisioner_sha256` | the extracted `tambo` bytes that get installed |

They are not interchangeable. The archive also holds another executable, timestamps and
compression, and a checksum of it says nothing about a file extracted earlier.

```sh
python3 scripts/verify-linux-job-runtime.py provisioner TAMBO_ARCHIVE \
  --archive-sha256 ARCHIVE_SHA256 --provisioner-sha256 ELF_SHA256 --output provisioner
./provisioner job-runtime --directory linux-x86_64-job-runtime \
  --manifest-sha256 MANIFEST_SHA256
```

The first command also requires an x86_64 ELF with the normal glibc loader, no
library search path, and only reviewed host libraries and glibc versions. The
second is a read-only preview by the provisioner itself.

## Signed provenance

Signing is a later step for the existing release publisher. This source creates no
key and no signature. The statement is canonical JSON as defined in
[frozen candidate inputs](release-candidate-manifest.md), with exactly these fields:

| Field | Value |
| --- | --- |
| `schema` | `linux-job-runtime-provenance/v1` |
| `platform`, `architecture` | `linux`, `x86_64` |
| `source_commit` | full Tambo commit that built both artifacts |
| `sources_sha256` | SHA256 of `sources.json` at that commit |
| `build` | `run_id` (string) and `attempt` (positive integer) |
| `runtime_archive_sha256`, `runtime_manifest_sha256` | the runtime |
| `provisioner_archive_sha256`, `provisioner_sha256` | the provisioner |

The signature is a detached Ed25519 signature over the whole file. The verifier
needs the public key file and its separately obtained SHA256:

```sh
python3 scripts/verify-linux-job-runtime.py provenance STATEMENT SIGNATURE \
  PUBLIC_KEY PUBLIC_KEY_SHA256 \
  --runtime-archive RUNTIME_ARCHIVE --provisioner-archive TAMBO_ARCHIVE
```

It checks the signature first, then hashes and inspects both archives.

Independent verification is done by somebody other than the builder and the signer:

1. Check out `source_commit`, fetch the inputs and rebuild the runtime. Compare the
   manifest and `tar_sha256`, and hash the published runtime archive.
2. Download the Tambo release archive, hash it, extract `tambo` and hash that file.
3. Take the key digest from a channel other than the download, then run
   `provenance` and compare its four digests with your own.

A digest printed by a build, or read from the artifact it describes, is not review
evidence. The verifier has no default digests for this reason.

## Release inventory

`scripts/check-release-assets.sh` refuses a release directory that holds
`linux-x86_64-job-runtime.tar.gz` unless
`docs/operator-packets/linux-job-runtime/artifact.json` exists and its
`archive_sha256` and `manifest_sha256` match. The independent reviewer adds that
file. `TAMBO_EXPECT_LINUX_JOB_RUNTIME=1` also makes a missing runtime an error. The
release workflow does not build or attach the Linux runtime yet.

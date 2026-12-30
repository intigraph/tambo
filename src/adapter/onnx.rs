//! Published Quipu binaries load ONNX Runtime dynamically and do not ship it.
//! The loader checks beside the executable before the system path, so a missing
//! library can be supplied there. These are the official ONNX Runtime 1.23.2 CPU
//! releases, with the archive checksums Quipu pins in `build/onnx_catalogue.rs`.
use std::{env, fs, io, path::Path};

use anyhow::{bail, Context, Result};
use flate2::read::GzDecoder;

use super::{download_https, manifest::sha256_file, owned_quipu_bin, quipu_release_target};

struct Distribution {
    url: &'static str,
    archive_sha256: &'static str,
    member: &'static str,
}

fn distribution(target: &str) -> Result<Distribution> {
    Ok(match target {
        "x86_64-unknown-linux-gnu" => Distribution {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-linux-x64-1.23.2.tgz",
            archive_sha256: "1fa4dcaef22f6f7d5cd81b28c2800414350c10116f5fdd46a2160082551c5f9b",
            member: "onnxruntime-linux-x64-1.23.2/lib/libonnxruntime.so.1.23.2",
        },
        "aarch64-unknown-linux-gnu" => Distribution {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-linux-aarch64-1.23.2.tgz",
            archive_sha256: "7c63c73560ed76b1fac6cff8204ffe34fe180e70d6582b5332ec094810241e5c",
            member: "onnxruntime-linux-aarch64-1.23.2/lib/libonnxruntime.so.1.23.2",
        },
        "x86_64-apple-darwin" => Distribution {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-osx-x86_64-1.23.2.tgz",
            archive_sha256: "d10359e16347b57d9959f7e80a225a5b4a66ed7d7e007274a15cae86836485a6",
            member: "onnxruntime-osx-x86_64-1.23.2/lib/libonnxruntime.1.23.2.dylib",
        },
        "aarch64-apple-darwin" => Distribution {
            url: "https://github.com/microsoft/onnxruntime/releases/download/v1.23.2/onnxruntime-osx-arm64-1.23.2.tgz",
            archive_sha256: "b4d513ab2b26f088c66891dbbc1408166708773d7cc4163de7bdca0e9bbb7856",
            member: "onnxruntime-osx-arm64-1.23.2/lib/libonnxruntime.1.23.2.dylib",
        },
        _ => bail!("no pinned ONNX Runtime for {target}"),
    })
}

pub(crate) fn repair_missing_runtime(client: &Path, stderr: &[u8]) -> Result<bool> {
    let library = if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    };
    let error = String::from_utf8_lossy(stderr);
    if env::var_os("ORT_DYLIB_PATH").is_some_and(|path| !path.is_empty())
        || !error.contains("Failed to load ONNX Runtime dylib")
        || !error.contains(&format!("failed to load from `{library}`"))
    {
        return Ok(false);
    }
    let bin = owned_quipu_bin()?;
    let destination = bin.join(library);
    if client != bin.join("quipu")
        || !client.symlink_metadata()?.is_file()
        || destination.symlink_metadata().is_ok()
    {
        return Ok(false);
    }
    let pin = distribution(quipu_release_target()?)?;
    let temp = tempfile::tempdir()?;
    let archive = temp.path().join("runtime.tgz");
    println!(
        "quipu search: installing missing ONNX Runtime at {}",
        destination.display()
    );
    download_https(pin.url, &archive)?;
    install(&archive, pin.archive_sha256, pin.member, &destination)?;
    Ok(true)
}

fn install(archive: &Path, digest: &str, member: &str, destination: &Path) -> Result<()> {
    if sha256_file(archive)? != digest {
        bail!("ONNX Runtime archive checksum mismatch");
    }
    let mut tar = tar::Archive::new(GzDecoder::new(fs::File::open(archive)?));
    for entry in tar.entries()? {
        let mut entry = entry?;
        if entry.path()? == Path::new(member) && entry.header().entry_type().is_file() {
            let mut staged = tempfile::NamedTempFile::new_in(
                destination.parent().context("runtime directory")?,
            )?;
            io::copy(&mut entry, &mut staged)?;
            staged
                .persist_noclobber(destination)
                .context("install ONNX Runtime without replacing existing files")?;
            return Ok(());
        }
    }
    bail!("ONNX Runtime archive omitted {member}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::{write::GzEncoder, Compression};

    #[test]
    fn runtime_requires_pinned_archive_and_exact_member_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("runtime.tgz");
        let destination = dir.path().join("runtime");
        let writer = GzEncoder::new(fs::File::create(&archive).unwrap(), Compression::fast());
        let mut tar = tar::Builder::new(writer);
        let mut header = tar::Header::new_gnu();
        header.set_size(4);
        header.set_cksum();
        tar.append_data(&mut header, "lib/core", &b"test"[..])
            .unwrap();
        tar.into_inner().unwrap().finish().unwrap();
        let digest = sha256_file(&archive).unwrap();
        assert!(install(&archive, "wrong", "lib/core", &destination).is_err());
        assert!(install(&archive, &digest, "other/core", &destination).is_err());
        assert!(!destination.exists());
        install(&archive, &digest, "lib/core", &destination).unwrap();
        assert_eq!(fs::read(&destination).unwrap(), b"test");
        fs::write(&destination, "existing").unwrap();
        assert!(install(&archive, &digest, "lib/core", &destination).is_err());
        assert_eq!(fs::read(destination).unwrap(), b"existing");
    }
}

// This file is part of compact-zed.
// Copyright (C) 2025 Midnight Foundation
// SPDX-License-Identifier: Apache-2.0
// Licensed under the Apache License, Version 2.0 (the "License");
// You may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
// http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use flate2::read::GzDecoder;
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
};
use zed_extension_api::{self as zed, LanguageServerId, Result};

const GITHUB_REPOSITORY: &str = "lowhung/compact-lsp";
const INSTALL_DIRECTORY_PREFIX: &str = "compact-lsp-";
const LANGUAGE_SERVER_EXECUTABLES: [&str; 2] = ["compact-lsp", "compact-language-server"];

/// Archive formats published by the compact-lsp release workflow.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum ArchiveKind {
    TarGz,
    Zip,
}

/// Platform-specific release asset and the format needed to extract it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct ReleaseAsset {
    archive_kind: ArchiveKind,
    name: &'static str,
}

/// Zed extension state retained for the lifetime of the language-server adapter.
struct CompactExtension {
    /// Last known executable, avoiding repeated filesystem and network work in one session.
    cached_binary_path: Option<String>,
}

impl CompactExtension {
    /// Resolve the executable Zed should launch.
    ///
    /// A user-managed executable on `PATH` always wins. Otherwise this reuses
    /// the session cache or installs a verified GitHub release.
    fn language_server_binary_path(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<String> {
        if let Some(path) = LANGUAGE_SERVER_EXECUTABLES
            .iter()
            .find_map(|executable| worktree.which(executable))
        {
            return Ok(path);
        }

        if let Some(path) = self
            .cached_binary_path
            .as_deref()
            .filter(|path| is_file(path))
        {
            return Ok(path.to_string());
        }

        match self.download_language_server(language_server_id) {
            Ok(path) => {
                self.cached_binary_path = Some(path.clone());
                Ok(path)
            }
            Err(error) => {
                zed::set_language_server_installation_status(
                    language_server_id,
                    &zed::LanguageServerInstallationStatus::Failed(error.clone()),
                );
                Err(error)
            }
        }
    }

    /// Install the newest compatible release and return its cached executable.
    ///
    /// The archive and `SHA256SUMS` are downloaded as plain files so the archive
    /// can be verified before extraction. If GitHub cannot be reached, the newest
    /// valid managed installation is used as an offline fallback.
    fn download_language_server(&self, language_server_id: &LanguageServerId) -> Result<String> {
        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::CheckingForUpdate,
        );

        let release = match zed::latest_github_release(
            GITHUB_REPOSITORY,
            zed::GithubReleaseOptions {
                require_assets: true,
                pre_release: true,
            },
        ) {
            Ok(release) => release,
            Err(error) => {
                if let Some(path) = newest_installed_binary() {
                    zed::set_language_server_installation_status(
                        language_server_id,
                        &zed::LanguageServerInstallationStatus::None,
                    );
                    return Ok(path);
                }

                return Err(format!(
                    "failed to find a compact-lsp release and no cached installation is available: \
                     {error}"
                ));
            }
        };

        let asset = release_asset(zed::current_platform())?;
        let binary_name = binary_name();
        let version_directory = install_directory(&release.version)?;
        let binary_path = Path::new(&version_directory).join(binary_name);

        if binary_path.is_file() {
            zed::set_language_server_installation_status(
                language_server_id,
                &zed::LanguageServerInstallationStatus::None,
            );
            return Ok(path_string(&binary_path));
        }

        let release_asset = release
            .assets
            .iter()
            .find(|candidate| candidate.name == asset.name)
            .ok_or_else(|| {
                format!(
                    "compact-lsp release {} does not contain the required asset {}",
                    release.version, asset.name
                )
            })?;
        let checksums_asset = release
            .assets
            .iter()
            .find(|candidate| candidate.name == "SHA256SUMS")
            .ok_or_else(|| {
                format!(
                    "compact-lsp release {} does not contain SHA256SUMS",
                    release.version
                )
            })?;

        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::Downloading,
        );

        let download_directory = Path::new("compact-lsp-download");
        cleanup_downloads(download_directory);
        fs::create_dir_all(download_directory)
            .map_err(|error| format!("failed to create compact-lsp download directory: {error}"))?;
        let archive_path = download_directory.join(asset.name);
        let checksums_path = download_directory.join("SHA256SUMS");

        zed::download_file(
            &checksums_asset.download_url,
            &path_string(&checksums_path),
            zed::DownloadedFileType::Uncompressed,
        )
        .map_err(|error| format!("failed to download compact-lsp checksums: {error}"))?;
        zed::download_file(
            &release_asset.download_url,
            &path_string(&archive_path),
            zed::DownloadedFileType::Uncompressed,
        )
        .map_err(|error| format!("failed to download {}: {error}", asset.name))?;

        verify_archive_checksum(&archive_path, &checksums_path, asset.name)?;

        fs::remove_dir_all(&version_directory).ok();
        fs::create_dir_all(&version_directory)
            .map_err(|error| format!("failed to create compact-lsp install directory: {error}"))?;
        extract_archive(
            &archive_path,
            Path::new(&version_directory),
            asset.archive_kind,
        )?;

        if !binary_path.is_file() {
            return Err(format!(
                "{} did not contain the expected {} executable",
                asset.name, binary_name
            ));
        }

        if !matches!(zed::current_platform().0, zed::Os::Windows) {
            zed::make_file_executable(&path_string(&binary_path))
                .map_err(|error| format!("failed to make compact-lsp executable: {error}"))?;
        }

        cleanup_downloads(download_directory);
        remove_old_installations(&version_directory);
        zed::set_language_server_installation_status(
            language_server_id,
            &zed::LanguageServerInstallationStatus::None,
        );

        Ok(path_string(&binary_path))
    }
}

impl zed::Extension for CompactExtension {
    /// Create an adapter without a session-local executable cache.
    fn new() -> Self {
        Self {
            cached_binary_path: None,
        }
    }

    /// Build the command Zed uses to start compact-lsp over stdio.
    fn language_server_command(
        &mut self,
        language_server_id: &LanguageServerId,
        worktree: &zed::Worktree,
    ) -> Result<zed::Command> {
        Ok(zed::Command {
            command: self.language_server_binary_path(language_server_id, worktree)?,
            args: vec![],
            env: vec![],
        })
    }
}

/// Map a Zed runtime platform to the exact release asset it can execute.
///
/// Unsupported combinations fail explicitly instead of downloading a binary
/// for a different architecture.
fn release_asset(platform: (zed::Os, zed::Architecture)) -> Result<ReleaseAsset> {
    match platform {
        (zed::Os::Mac, zed::Architecture::Aarch64) => Ok(ReleaseAsset {
            archive_kind: ArchiveKind::TarGz,
            name: "compact-lsp-macos-arm64.tar.gz",
        }),
        (zed::Os::Mac, zed::Architecture::X8664) => Ok(ReleaseAsset {
            archive_kind: ArchiveKind::TarGz,
            name: "compact-lsp-macos-x86_64.tar.gz",
        }),
        (zed::Os::Linux, zed::Architecture::X8664) => Ok(ReleaseAsset {
            archive_kind: ArchiveKind::TarGz,
            name: "compact-lsp-linux-x86_64.tar.gz",
        }),
        (zed::Os::Windows, zed::Architecture::X8664) => Ok(ReleaseAsset {
            archive_kind: ArchiveKind::Zip,
            name: "compact-lsp-windows-x86_64.zip",
        }),
        (os, architecture) => Err(format!(
            "compact-lsp does not publish a release for {os:?}/{architecture:?}; install \
             compact-lsp on PATH or configure lsp.compact.binary.path"
        )),
    }
}

/// Return the platform-specific executable filename expected inside an archive.
fn binary_name() -> &'static str {
    if matches!(zed::current_platform().0, zed::Os::Windows) {
        "compact-lsp.exe"
    } else {
        "compact-lsp"
    }
}

/// Build a versioned cache directory after rejecting unsafe release tag names.
fn install_directory(version: &str) -> Result<String> {
    if version.is_empty()
        || !version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_'))
    {
        return Err(format!(
            "compact-lsp release has an unsafe version name: {version:?}"
        ));
    }

    Ok(format!("{INSTALL_DIRECTORY_PREFIX}{version}"))
}

/// Verify an archive against its exact entry in the downloaded `SHA256SUMS`.
fn verify_archive_checksum(
    archive_path: &Path,
    checksums_path: &Path,
    asset_name: &str,
) -> Result<()> {
    let checksums = fs::read_to_string(checksums_path)
        .map_err(|error| format!("failed to read SHA256SUMS: {error}"))?;
    let expected = checksum_for_asset(&checksums, asset_name).ok_or_else(|| {
        format!("SHA256SUMS does not contain a checksum for the required asset {asset_name}")
    })?;
    let actual = sha256_file(archive_path)?;

    if !actual.eq_ignore_ascii_case(expected) {
        return Err(format!(
            "checksum mismatch for {asset_name}: expected {expected}, received {actual}"
        ));
    }

    Ok(())
}

/// Parse a valid 64-character SHA-256 entry for one release asset.
///
/// Both the two-space Unix format and the `*filename` binary marker are accepted.
fn checksum_for_asset<'a>(checksums: &'a str, asset_name: &str) -> Option<&'a str> {
    checksums.lines().find_map(|line| {
        let mut fields = line.split_whitespace();
        let checksum = fields.next()?;
        let name = fields.next()?.trim_start_matches('*');

        (name == asset_name
            && checksum.len() == 64
            && checksum.bytes().all(|byte| byte.is_ascii_hexdigit()))
        .then_some(checksum)
    })
}

/// Compute a lowercase SHA-256 digest without loading the whole archive into memory.
fn sha256_file(path: &Path) -> Result<String> {
    let mut file =
        File::open(path).map_err(|error| format!("failed to open downloaded asset: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];

    loop {
        let bytes_read = file
            .read(&mut buffer)
            .map_err(|error| format!("failed to read downloaded asset: {error}"))?;
        if bytes_read == 0 {
            break;
        }
        hasher.update(&buffer[..bytes_read]);
    }

    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// Extract a verified release archive into its versioned installation directory.
fn extract_archive(archive_path: &Path, destination: &Path, kind: ArchiveKind) -> Result<()> {
    match kind {
        ArchiveKind::TarGz => {
            let archive = File::open(archive_path)
                .map_err(|error| format!("failed to open compact-lsp archive: {error}"))?;
            tar::Archive::new(GzDecoder::new(archive))
                .unpack(destination)
                .map_err(|error| format!("failed to extract compact-lsp archive: {error}"))
        }
        ArchiveKind::Zip => extract_zip(archive_path, destination),
    }
}

/// Extract a ZIP while rejecting entries that would escape the destination.
fn extract_zip(archive_path: &Path, destination: &Path) -> Result<()> {
    let archive = File::open(archive_path)
        .map_err(|error| format!("failed to open compact-lsp archive: {error}"))?;
    let mut archive = zip::ZipArchive::new(archive)
        .map_err(|error| format!("failed to read compact-lsp ZIP archive: {error}"))?;

    for index in 0..archive.len() {
        let mut entry = archive
            .by_index(index)
            .map_err(|error| format!("failed to read compact-lsp ZIP entry: {error}"))?;
        let Some(relative_path) = entry.enclosed_name() else {
            return Err(format!(
                "compact-lsp ZIP contains an unsafe path: {}",
                entry.name()
            ));
        };
        let output_path = destination.join(relative_path);

        if entry.is_dir() {
            fs::create_dir_all(&output_path)
                .map_err(|error| format!("failed to create ZIP directory: {error}"))?;
            continue;
        }

        if let Some(parent) = output_path.parent() {
            fs::create_dir_all(parent)
                .map_err(|error| format!("failed to create ZIP directory: {error}"))?;
        }
        let mut output = File::create(&output_path)
            .map_err(|error| format!("failed to create extracted file: {error}"))?;
        io::copy(&mut entry, &mut output)
            .map_err(|error| format!("failed to extract compact-lsp ZIP entry: {error}"))?;
    }

    Ok(())
}

/// Find the most recently modified valid managed executable for offline use.
fn newest_installed_binary() -> Option<String> {
    fs::read_dir(".")
        .ok()?
        .filter_map(std::result::Result::ok)
        .filter(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(INSTALL_DIRECTORY_PREFIX))
        })
        .filter_map(|entry| {
            let path = entry.path().join(binary_name());
            let modified = path.metadata().ok()?.modified().ok()?;
            path.is_file().then_some((modified, path))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path_string(&path))
}

/// Remove obsolete managed versions after a replacement installs successfully.
///
/// Only directories with the extension's `compact-lsp-` prefix are considered.
fn remove_old_installations(current: &str) {
    let Ok(entries) = fs::read_dir(".") else {
        return;
    };

    for entry in entries.filter_map(std::result::Result::ok) {
        let path = entry.path();
        let is_old_installation = path != Path::new(current)
            && entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.starts_with(INSTALL_DIRECTORY_PREFIX));
        if is_old_installation {
            fs::remove_dir_all(path).ok();
        }
    }
}

/// Best-effort cleanup for the extension-owned temporary download directory.
fn cleanup_downloads(path: &Path) {
    fs::remove_dir_all(path).ok();
}

/// Convert a local path to the owned string required by the Zed extension API.
fn path_string(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Return whether a cached path still points to a regular file.
fn is_file(path: &str) -> bool {
    fs::metadata(path).is_ok_and(|metadata| metadata.is_file())
}

zed::register_extension!(CompactExtension);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_supported_release_assets() {
        assert_eq!(
            release_asset((zed::Os::Mac, zed::Architecture::Aarch64)).unwrap(),
            ReleaseAsset {
                archive_kind: ArchiveKind::TarGz,
                name: "compact-lsp-macos-arm64.tar.gz",
            }
        );
        assert_eq!(
            release_asset((zed::Os::Mac, zed::Architecture::X8664)).unwrap(),
            ReleaseAsset {
                archive_kind: ArchiveKind::TarGz,
                name: "compact-lsp-macos-x86_64.tar.gz",
            }
        );
        assert_eq!(
            release_asset((zed::Os::Linux, zed::Architecture::X8664)).unwrap(),
            ReleaseAsset {
                archive_kind: ArchiveKind::TarGz,
                name: "compact-lsp-linux-x86_64.tar.gz",
            }
        );
        assert_eq!(
            release_asset((zed::Os::Windows, zed::Architecture::X8664)).unwrap(),
            ReleaseAsset {
                archive_kind: ArchiveKind::Zip,
                name: "compact-lsp-windows-x86_64.zip",
            }
        );
    }

    #[test]
    fn rejects_unsupported_release_assets() {
        let error = release_asset((zed::Os::Linux, zed::Architecture::Aarch64)).unwrap_err();
        assert!(error.contains("install compact-lsp on PATH"));
    }

    #[test]
    fn parses_unix_and_windows_checksum_entries() {
        let checksums = "\
0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  compact-lsp-linux-x86_64.tar.gz
abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789 *compact-lsp-windows-x86_64.zip
";

        assert_eq!(
            checksum_for_asset(checksums, "compact-lsp-linux-x86_64.tar.gz"),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            checksum_for_asset(checksums, "compact-lsp-windows-x86_64.zip"),
            Some("abcdef0123456789abcdef0123456789abcdef0123456789abcdef0123456789")
        );
        assert_eq!(checksum_for_asset(checksums, "missing.tar.gz"), None);
    }

    #[test]
    fn rejects_invalid_checksum_entries() {
        assert_eq!(
            checksum_for_asset(
                "not-a-checksum  compact-lsp-linux-x86_64.tar.gz",
                "compact-lsp-linux-x86_64.tar.gz"
            ),
            None
        );
    }

    #[test]
    fn accepts_safe_release_versions_and_rejects_paths() {
        assert_eq!(
            install_directory("v0.2.0-beta.1").unwrap(),
            "compact-lsp-v0.2.0-beta.1"
        );
        assert!(install_directory("../escape").is_err());
        assert!(install_directory("release/name").is_err());
        assert!(install_directory("").is_err());
    }

    #[test]
    fn rejects_an_asset_that_does_not_match_its_checksum() {
        let directory = std::env::temp_dir().join(format!(
            "compact-zed-checksum-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&directory).unwrap();
        let archive_path = directory.join("compact-lsp-linux-x86_64.tar.gz");
        let checksums_path = directory.join("SHA256SUMS");
        fs::write(&archive_path, b"compact-lsp release").unwrap();

        let actual = sha256_file(&archive_path).unwrap();
        fs::write(
            &checksums_path,
            format!("{actual}  compact-lsp-linux-x86_64.tar.gz\n"),
        )
        .unwrap();
        verify_archive_checksum(
            &archive_path,
            &checksums_path,
            "compact-lsp-linux-x86_64.tar.gz",
        )
        .unwrap();

        fs::write(
            &checksums_path,
            format!("{}  compact-lsp-linux-x86_64.tar.gz\n", "0".repeat(64)),
        )
        .unwrap();
        let error = verify_archive_checksum(
            &archive_path,
            &checksums_path,
            "compact-lsp-linux-x86_64.tar.gz",
        )
        .unwrap_err();
        assert!(error.contains("checksum mismatch"));

        fs::remove_dir_all(directory).unwrap();
    }
}

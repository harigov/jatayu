//! The stable-diffusion.cpp release for this system and processor. Why this
//! one is at [`SD_CLI_ID`](super::SD_CLI_ID).

use super::Source;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
pub(super) const SOURCES: &[Source] = &[Source::File {
    url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1043-3be2378/sd-master-3be2378-bin-Linux-Ubuntu-24.04-x86_64.zip",
    file: super::ModelFile {
        dest: super::image::SD_CLI_ARCHIVE,
        sha256: "01e1c773c1bc2a6276952f6dbd13294e58b7255c659b4a770086934c4e8fad3a",
        bytes: 27_322_680,
    },
}];

#[cfg(target_os = "macos")]
pub(super) const SOURCES: &[Source] = &[Source::File {
    url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1043-3be2378/sd-master-3be2378-bin-Darwin-macOS-26.6.2-arm64.zip",
    file: super::ModelFile {
        dest: super::image::SD_CLI_ARCHIVE,
        sha256: "ec40c7b84d86333ea89a9a52745fce25c3081122f6207a4370f35b504df99252",
        bytes: 37_650_853,
    },
}];

#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
pub(super) const SOURCES: &[Source] = &[Source::File {
    url: "https://github.com/leejet/stable-diffusion.cpp/releases/download/master-1043-3be2378/sd-master-3be2378-bin-win-cpu-x64.zip",
    file: super::ModelFile {
        dest: super::image::SD_CLI_ARCHIVE,
        sha256: "10ef877a334c97d014e3e23b4bf6c9077f6b78ff9da3bb157664d2103cb1ae0f",
        bytes: 18_067_084,
    },
}];

/// Nothing is published for any other system or processor -- Linux or
/// Windows on ARM among them -- and [`super::start_download`] says so rather
/// than fetch a build that would not start.
#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    target_os = "macos",
    all(target_os = "windows", target_arch = "x86_64"),
)))]
pub(super) const SOURCES: &[Source] = &[];

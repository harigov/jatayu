//! The image engine on a system where a process's environment can be
//! chosen.

use std::process::Command;

pub(super) const BIN: &str = "sd-cli";

/// On a server holding several people the engine gets only `env_allowed`'s
/// part of the environment; a personal installation's goes on whole.
pub(super) fn limit_environment(cmd: &mut Command) {
    if jatayu_core::host::is_multi_user() {
        cmd.env_clear();
        cmd.envs(std::env::vars_os().filter(|(name, _)| name.to_str().is_some_and(env_allowed)));
    }
}

/// Whether a variable of the server's environment reaches `sd-cli`: the
/// locale, search path and home, the driver families a GPU backend reads, and
/// the loader's path. Nothing that begins `JATAYU_`.
fn env_allowed(name: &str) -> bool {
    const EXACT: &[&str] = &[
        "HOME",
        "PATH",
        "LANG",
        "LC_ALL",
        "LC_CTYPE",
        "TMPDIR",
        "LD_LIBRARY_PATH",
        "DISPLAY",
        "WAYLAND_DISPLAY",
    ];
    const PREFIXES: &[&str] = &[
        "XDG_",
        "VK_",
        "MESA_",
        "GGML_",
        "CUDA_",
        "HIP_",
        "HSA_",
        "ROCM_",
        "ROCR_",
        "NVIDIA_",
        "DRI_",
        "RADV_",
        "AMD_VULKAN_",
        "__NV_",
        "__GLX_",
        "__VK_",
        "ONEAPI_",
        "SYCL_",
        "OCL_ICD_",
        "LIBGL_",
    ];
    EXACT.contains(&name) || PREFIXES.iter().any(|p| name.starts_with(p))
}

#[cfg(test)]
mod tests {
    use super::super::paint_in;
    use crate::error::codes;
    use crate::local::files::ImageWeightPaths;
    use jatayu_core::imagegen::LocalImageModel;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    fn weights(dir: &Path) -> ImageWeightPaths {
        ImageWeightPaths {
            diffusion: dir.join("diffusion.gguf"),
            text_encoder: dir.join("encoder.gguf"),
            vae: dir.join("vae.safetensors"),
        }
    }

    /// A stand-in `sd-cli`: a shell script that keeps its arguments beside
    /// itself, runs `body`, and writes a PNG header to `-o`.
    fn stand_in(dir: &Path, body: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let bin = dir.join("sd-cli");
        let script = format!(
            "#!/bin/sh\n\
             printf '%s\\n' \"$@\" > \"$(dirname \"$0\")/args\"\n\
             {body}\n\
             out=\n\
             prev=\n\
             for a in \"$@\"; do\n\
               if [ \"$prev\" = -o ]; then out=$a; fi\n\
               prev=$a\n\
             done\n\
             printf '\\211PNG\\r\\n\\032\\n' > \"$out\"\n"
        );
        std::fs::write(&bin, script).unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        bin
    }

    #[test]
    fn a_stand_in_engine_is_handed_the_weights_and_its_png_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(dir.path(), "");
        for model in LocalImageModel::ALL {
            let png = paint_in(
                &bin,
                model,
                &weights(dir.path()),
                "a red fox",
                (768, 512),
                None,
                &Default::default(),
            )
            .unwrap();
            assert!(png.starts_with(b"\x89PNG"));
            let args = std::fs::read_to_string(dir.path().join("args")).unwrap();
            let args: Vec<&str> = args.lines().collect();
            let after = |flag: &str| {
                let at = args.iter().position(|a| *a == flag).unwrap_or_else(|| {
                    panic!("{flag} was not passed: {args:?}");
                });
                args[at + 1]
            };
            assert!(after("--diffusion-model").ends_with("diffusion.gguf"));
            assert!(after("--llm").ends_with("encoder.gguf"));
            assert!(after("--vae").ends_with("vae.safetensors"));
            assert_eq!(after("--steps"), model.steps().to_string());
            assert_eq!(after("-p"), "a red fox");
            assert_eq!((after("-W"), after("-H")), ("768", "512"));
            assert!(args.contains(&"--diffusion-fa"), "{model:?}: {args:?}");
            assert!(args.contains(&"--offload-to-cpu"), "{model:?}: {args:?}");
        }
    }

    /// More than a pipe holds, written before the engine exits: the run ends
    /// when the engine does, not at the ten-minute timeout.
    #[test]
    fn an_engine_that_says_a_lot_does_not_stall() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(dir.path(), "head -c 1000000 /dev/zero | tr '\\0' x >&2");
        let started = Instant::now();
        paint_in(
            &bin,
            LocalImageModel::Flux2KleinQ4,
            &weights(dir.path()),
            "a fox",
            (512, 512),
            None,
            &Default::default(),
        )
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(60));
    }

    #[test]
    fn a_failure_is_explained_in_the_engines_last_words() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(dir.path(), "echo 'loading' >&2; echo 'unknown model type' >&2; exit 3");
        let err = paint_in(
            &bin,
            LocalImageModel::ZImageTurboQ4,
            &weights(dir.path()),
            "a fox",
            (512, 512),
            None,
            &Default::default(),
        )
        .unwrap_err();
        assert_eq!(err.code, codes::INVALID);
        assert!(err.message.contains("unknown model type"), "{}", err.message);

        let bin = stand_in(
            dir.path(),
            "echo \"sd-cli: /lib/x86_64-linux-gnu/libc.so.6: version \\`GLIBC_2.38' not found\" >&2; exit 1",
        );
        let err = paint_in(
            &bin,
            LocalImageModel::ZImageTurboQ4,
            &weights(dir.path()),
            "a fox",
            (512, 512),
            None,
            &Default::default(),
        )
        .unwrap_err();
        assert_eq!(err.code, codes::UNSUPPORTED);
        assert!(err.message.contains("Ubuntu 24.04"), "{}", err.message);
    }

    /// A picture nobody waits for any more is minutes of a graphics card.
    #[test]
    fn an_engine_is_stopped_when_nobody_wants_the_picture() {
        let dir = tempfile::tempdir().unwrap();
        let bin = stand_in(dir.path(), "exec sleep 60");
        let stop = std::sync::atomic::AtomicBool::new(false);
        let started = Instant::now();
        let err = std::thread::scope(|threads| {
            threads.spawn(|| {
                std::thread::sleep(Duration::from_millis(300));
                stop.store(true, std::sync::atomic::Ordering::Relaxed);
            });
            let model = LocalImageModel::ZImageTurboQ4;
            paint_in(&bin, model, &weights(dir.path()), "a fox", (512, 512), None, &stop)
                .unwrap_err()
        });
        assert_eq!(err.code, codes::CANCELLED);
        assert!(started.elapsed() < Duration::from_secs(30));
    }
}

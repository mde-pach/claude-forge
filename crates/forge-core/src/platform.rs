//! The machine Forge runs on, as release assets name it (spec 12 Formats, "Platforms").

use std::fmt;

/// An operating system Forge publishes for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    /// Linux.
    Linux,
    /// macOS.
    Darwin,
}

/// A processor architecture Forge publishes for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Arch {
    /// x86_64 (amd64).
    X86_64,
    /// aarch64 (arm64).
    Aarch64,
}

/// The C library of a Linux machine (macOS has one).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Libc {
    /// glibc, or macOS's.
    System,
    /// musl (Alpine and other static-first systems).
    Musl,
}

/// An operating system and processor pair.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Platform {
    /// The operating system.
    pub os: Os,
    /// The processor.
    pub arch: Arch,
    /// The C library.
    pub libc: Libc,
}

impl Os {
    /// The system this program runs on; `None` on one Forge publishes nothing for (spec 12).
    pub fn current() -> Option<Os> {
        if cfg!(target_os = "linux") {
            Some(Os::Linux)
        } else if cfg!(target_os = "macos") {
            Some(Os::Darwin)
        } else {
            None
        }
    }
}

impl Platform {
    /// This machine; `None` on a platform Forge publishes nothing for (spec 12).
    pub fn current() -> Option<Platform> {
        let os = Os::current()?;
        let arch = if cfg!(target_arch = "x86_64") {
            Arch::X86_64
        } else if cfg!(target_arch = "aarch64") {
            Arch::Aarch64
        } else {
            return None;
        };
        let libc = if os == Os::Linux && linux_is_musl() { Libc::Musl } else { Libc::System };
        Some(Platform { os, arch, libc })
    }

    /// The target triple of Forge's own archive for this platform (Linux archives are static musl builds, spec 12).
    pub fn forge_triple(&self) -> &'static str {
        match (self.os, self.arch) {
            (Os::Linux, Arch::X86_64) => "x86_64-unknown-linux-musl",
            (Os::Linux, Arch::Aarch64) => "aarch64-unknown-linux-musl",
            (Os::Darwin, Arch::X86_64) => "x86_64-apple-darwin",
            (Os::Darwin, Arch::Aarch64) => "aarch64-apple-darwin",
        }
    }

    /// The operating system as `uname -s` writes it (`Linux`, `Darwin`).
    pub fn os_name(&self) -> &'static str {
        match self.os {
            Os::Linux => "Linux",
            Os::Darwin => "Darwin",
        }
    }

    /// The processor as `uname -m` writes it on this OS (`x86_64`, `aarch64` on Linux, `arm64` on macOS).
    pub fn arch_name(&self) -> &'static str {
        match (self.os, self.arch) {
            (_, Arch::X86_64) => "x86_64",
            (Os::Linux, Arch::Aarch64) => "aarch64",
            (Os::Darwin, Arch::Aarch64) => "arm64",
        }
    }

    /// The system and the processor: `Linux-x86_64`.
    fn base_key(&self) -> String {
        format!("{}-{}", self.os_name(), self.arch_name())
    }

    /// The keys a release's assets for this platform are under, most specific first (`Linux-x86_64-musl`, then
    /// `Linux-x86_64`).
    pub fn asset_keys(&self) -> Vec<String> {
        let base = self.base_key();
        match self.libc {
            Libc::Musl => vec![format!("{base}-musl"), base],
            Libc::System => vec![base],
        }
    }
}

impl fmt::Display for Platform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.base_key())?;
        if self.libc == Libc::Musl {
            f.write_str(" (musl)")?;
        }
        Ok(())
    }
}

/// Whether the dynamic loader is musl's.
fn linux_is_musl() -> bool {
    std::fs::read_dir("/lib")
        .is_ok_and(|rd| rd.filter_map(Result::ok).any(|e| e.file_name().to_string_lossy().starts_with("ld-musl-")))
}

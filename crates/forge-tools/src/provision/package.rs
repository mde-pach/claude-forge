//! A pinned package installed by its ecosystem's installer (06.89–06.92), in place: its marker, written last, says that
//! it is complete.

use std::fs;
use std::path::{Path, PathBuf};

use forge_core::fs::{Mode, is_executable, is_same_place, write_atomic};
use forge_core::template::Template;
use forge_packs::model::package::PackageOf;
use forge_packs::model::support::Tool;
use forge_packs::model::tool_pin::{InstallHole, LAUNCHERS, LauncherHole};

use super::{INSTALL_TIMEOUT, Installer, MARKER, Pin, ProvisionError, Provisioner};
use crate::runner::{RunFailure, ToolRunner};

/// A pinned package, its installer and where it goes.
pub(super) struct Installing<'a> {
    pin: &'a Pin,
    package: &'a PackageOf,
    /// The tool installing the package's ecosystem, and how.
    by: &'a Tool,
    installer: &'a Installer,
    dir: &'a Path,
    tools: PathBuf,
}

impl Provisioner<'_> {
    /// The package `p` of `pin` in `dir`, by the tool that installs its ecosystem (06.89).
    pub(super) fn installing<'a>(
        &'a self,
        pin: &'a Pin,
        package: &'a PackageOf,
        dir: &'a Path,
    ) -> Result<Installing<'a>, ProvisionError> {
        let installer = self.world.catalog.installer(&package.ecosystem);
        let (by, installer) = installer.ok_or_else(|| ProvisionError::NoInstaller {
            tool: pin.tool.clone(),
            version: pin.version.clone(),
            ecosystem: package.ecosystem.clone(),
        })?;
        Ok(Installing { pin, package, by, installer, dir, tools: self.world.home.tool_shared_dir(&by.id) })
    }

    /// The installer's executable: Forge's own copy, installed first, else the machine's (06.89).
    fn installer_exe(&self, installing: &Installing<'_>) -> Result<PathBuf, ProvisionError> {
        let by = installing.by;
        if let Some(own) = &by.pin {
            return self.ensure(own);
        }
        let machines = by.programs.iter().find_map(|program| self.world.search.find(program));
        machines.ok_or_else(|| installing.failed(format!("{} is not installed on this machine", by.label)))
    }

    pub(super) fn install_package(&self, pin: &Pin, p: &PackageOf, dir: &Path) -> Result<PathBuf, ProvisionError> {
        let installing = self.installing(pin, p, dir)?;
        let installer_exe = self.installer_exe(&installing)?;
        Self::clear(pin, dir)?;
        forge_core::fs::private_dir(dir).map_err(Self::write_err(pin, "cannot create its directory"))?;
        self.run_installer(&installing, &installer_exe)?;
        if !installing.is_built() {
            let _ = fs::remove_dir_all(dir);
            return Err(ProvisionError::NoExecutable {
                by: installing.by.id.clone(),
                package: p.name.clone(),
                version: pin.version.clone(),
                program: pin.program().to_owned(),
            });
        }
        installing.write_launchers(&installer_exe)?;
        write_atomic(&dir.join(MARKER), format!("{} {}\n", pin.tool, pin.version).as_bytes(), Mode::Private)
            .map_err(Self::write_err(pin, "cannot finish the install"))?;
        Ok(installing.exe())
    }

    /// Writes the installer's files and runs it.
    fn run_installer(&self, installing: &Installing<'_>, exe: &Path) -> Result<(), ProvisionError> {
        let Installing { pin, by, installer, dir, .. } = *installing;
        for (file, text) in &installer.files {
            write_atomic(&dir.join(file), installing.fill(text, pin.program()).as_bytes(), Mode::Private)
                .map_err(Self::write_err(pin, format!("cannot write {file}")))?;
        }
        // From the tool's directory, so no project's or person's config of the installer applies (06.89).
        let argv: Vec<String> = std::iter::once(exe.to_string_lossy().into_owned())
            .chain(installer.args.iter().map(|a| installing.fill(a, pin.program())))
            .collect();
        let runner = ToolRunner::new((self.world.proc, self.world.home), &self.world.search, None);
        let mut inv = runner.invocation(by, &argv).cwd(dir).timeout(INSTALL_TIMEOUT);
        for (k, v) in &installer.env {
            inv = match v {
                Some(v) => inv.env(k, installing.fill(v, pin.program())),
                None => inv.env_remove(k),
            };
        }
        let out = runner.run(&by.id, &inv).map_err(|e| match e {
            RunFailure::CouldNotStart { error, .. } => installing.failed(error),
            stopped => installing.failed(stopped.to_string()),
        })?;
        if !out.status.success() {
            return Err(installing.failed(by.failure(&out.stdout, &out.stderr)));
        }
        Ok(())
    }
}

impl Installing<'_> {
    /// `text`, for the executable `program`.
    fn fill(&self, text: &Template<InstallHole>, program: &str) -> String {
        text.fill(|h| match h {
            InstallHole::Dir => self.dir.to_string_lossy(),
            InstallHole::Tools => self.tools.to_string_lossy(),
            InstallHole::Package(h) => h.value(&self.package.name, &self.pin.version, program).into(),
        })
    }

    /// Where the installer puts the executable `program`.
    fn built(&self, program: &str) -> PathBuf {
        self.dir.join(self.fill(&self.installer.program, program))
    }

    /// Whether the installer put the pin's executable there. A launched one need not be executable itself.
    fn is_built(&self) -> bool {
        let built = self.built(self.pin.program());
        if self.installer.launch.is_some() { built.exists() } else { is_executable(&built) }
    }

    /// The pin's executable: its launcher, when its installer's packages are launched, else what the installer built.
    pub(super) fn exe(&self) -> PathBuf {
        let program = self.pin.program();
        match self.installer.launch {
            Some(_) => self.dir.join(LAUNCHERS).join(program),
            None => self.built(program),
        }
    }

    /// The launcher of each of the pin's programs that the package has (06.172), when they are launched.
    fn write_launchers(&self, installer_exe: &Path) -> Result<(), ProvisionError> {
        let Some(words) = &self.installer.launch else { return Ok(()) };
        for program in &self.pin.programs {
            let built = self.built(program);
            if !built.exists() {
                continue;
            }
            let launcher = self.dir.join(LAUNCHERS).join(program);
            if is_same_place(&built, &launcher) {
                let _ = fs::remove_dir_all(self.dir);
                return Err(self.failed(format!(
                    "it puts {program} in {LAUNCHERS}/, where its launcher goes: `installer.program` is in another folder"
                )));
            }
            let word = |h: &LauncherHole| match h {
                LauncherHole::Dir => self.dir.to_string_lossy(),
                LauncherHole::Installer => installer_exe.to_string_lossy(),
                LauncherHole::Path => built.to_string_lossy(),
            };
            let argv: Vec<String> = words.iter().map(|w| w.fill(word)).collect();
            forge_core::shell::write_launcher(&launcher, &argv)
                .map_err(Provisioner::write_err(self.pin, "cannot write its launcher"))?;
        }
        Ok(())
    }

    /// The installer's failure, for `why`.
    fn failed(&self, why: String) -> ProvisionError {
        ProvisionError::Installer {
            by: self.by.id.clone(),
            tool: self.pin.tool.clone(),
            version: self.pin.version.clone(),
            why,
        }
    }
}

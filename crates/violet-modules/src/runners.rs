//! A language package is data, never a dynamic library or a shell fragment.
//! Keep the extension lookup static. Reading files and parsing a recipe happens
//! only on explicit install, diagnostics or execution.
use super::{Result, Status, ensure, slot, verified};
use serde::Deserialize;

pub struct Runner {
    pub kind: Kind,
    pub label: &'static str,
    pub tools: &'static str,
    pub extensions: &'static [&'static str],
    pub(super) package: &'static [u8],
}

macro_rules! catalog {
    ($( $variant:ident = $number:literal, $id:literal, $label:literal, $tools:literal, [$($ext:literal),+] );+ $(;)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u32)]
        pub enum Kind {
            Trajectory = 1,
            Ssh = 2,
            $($variant = $number,)+
        }
        impl Kind {
            pub fn name(self) -> &'static str {
                match self {
                    Kind::Trajectory => "trajectory",
                    Kind::Ssh => "ssh",
                    $(Kind::$variant => $id,)+
                }
            }
            pub fn runner(self) -> Option<&'static Runner> {
                match self {
                    Kind::Ssh | Kind::Trajectory => None,
                    _ => CATALOG.iter().find(|r| r.kind == self),
                }
            }
        }
        pub static CATALOG: &[Runner] = &[
            $(Runner {
                kind: Kind::$variant, label: $label, tools: $tools,
                extensions: &[$($ext),+],
                package: include_bytes!(concat!("../runners/", $id, ".vmod")),
            },)+
        ];
    };
}

catalog! {
    Python = 101, "python", "Python", "Python 3.7+", ["py", "pyw", "python"];
    JavaScript = 102, "javascript", "JavaScript", "Node.js", ["js", "cjs", "mjs"];
    TypeScript = 103, "typescript", "TypeScript", "Node.js 24+", ["ts", "cts", "mts"];
    C = 104, "c", "C", "GCC / Clang", ["c"];
    Cpp = 105, "cpp", "C++", "G++ / Clang++", ["cpp", "cc", "cxx", "c++"];
    Rust = 106, "rust", "Rust", "rustc", ["rs", "rust"];
    Go = 107, "go", "Go", "go", ["go"];
    Java = 108, "java", "Java", "JDK 11+", ["java"];
    Bash = 109, "bash", "Shell", "Bash", ["bash", "sh"];
    Ruby = 110, "ruby", "Ruby", "ruby", ["rb"];
}

pub fn for_extension(ext: &str) -> Option<&'static Runner> {
    CATALOG.iter().find(|r| r.extensions.contains(&ext))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Recipe<'a> {
    #[serde(borrow)]
    pub tools: Vec<&'a str>,
    #[serde(default, borrow)]
    pub windows: Vec<&'a str>,
    #[serde(borrow)]
    pub arguments: Vec<&'a str>,
    #[serde(default)]
    pub compile: bool,
}

impl Recipe<'_> {
    pub fn candidates(&self) -> &[&str] {
        if cfg!(windows) && !self.windows.is_empty() {
            &self.windows
        } else {
            &self.tools
        }
    }
}

impl Runner {
    /// Inspect tool names only. Running still requires a verified installed module.
    pub fn recipe(&self) -> Result<Recipe<'static>> {
        Ok(serde_json::from_slice(self.package)?)
    }
    pub fn matches(&self, bytes: &[u8]) -> bool {
        self.package == bytes
    }
    pub fn install(&self) -> Result<()> {
        slot(self.kind)?.install_bytes(self.package)
    }

    pub fn load(&self) -> Result<Recipe<'static>> {
        let module = slot(self.kind)?;
        ensure!(
            module.status() == Status::Installed,
            "Enable the language module first"
        );
        verified(&module.path, module.expected)?;
        self.recipe()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn recipes_are_independent_and_only_exact_packages_can_run() -> Result<()> {
        let dir = tempfile::tempdir()?;
        super::super::init(dir.path(), [None, None]);
        let mut seen = HashSet::new();
        for r in CATALOG {
            assert!(r.extensions.iter().all(|ext| seen.insert(ext)));
            assert!(r.load().is_err());
            r.install()?;
            let plan = r.load()?;
            assert!(!plan.tools.is_empty());
            assert!(plan.arguments.contains(&"{source}"));
            assert_eq!(plan.compile, plan.arguments.contains(&"{output}"));
            let s = slot(r.kind)?;
            assert!(s.checked().is_err());
            assert_eq!(super::super::identify(&s.path)?, r.kind);
            s.enable(false)?;
            assert!(r.load().is_err());
            s.enable(true)?;
            r.load()?;
            std::fs::write(&s.path, b"{}")?;
            assert!(super::super::identify(&s.path).is_err());
            assert!(r.load().is_err());
            assert!(super::super::install(r.kind, &s.path).is_err());
            r.install()?;
            super::super::uninstall(r.kind)?;
            assert!(r.load().is_err());
        }
        Ok(())
    }
}

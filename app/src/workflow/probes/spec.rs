//! Fixed, read-only discovery commands. No user-provided shell text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Tool {
    Wsl,
    Airflow,
    Structure,
    Capture,
    Tet,
}
impl Tool {
    pub const ALL: [Self; 5] = [
        Self::Wsl,
        Self::Airflow,
        Self::Structure,
        Self::Capture,
        Self::Tet,
    ];
    pub fn key(self) -> &'static str {
        match self {
            Self::Wsl => "wsl",
            Self::Airflow => "OpenFOAM",
            Self::Structure => "CalculiX",
            Self::Capture => "COLMAP",
            Self::Tet => "fTetWild",
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Wsl => "Linux subsystem",
            Self::Airflow => "Airflow toolchain",
            Self::Structure => "Structural solver",
            Self::Capture => "Photo reconstruction",
            Self::Tet => "Tetrahedral mesher",
        }
    }
    pub fn program(self) -> &'static str {
        match self {
            Self::Wsl | Self::Airflow => "wsl.exe",
            Self::Structure => "ccx",
            Self::Capture => "colmap",
            Self::Tet => "FloatTetwild_bin",
        }
    }
    pub fn args(self) -> &'static [&'static str] {
        match self {
            Self::Wsl => &["--status"],
            Self::Airflow => &["--exec", "foamVersion"],
            Self::Structure => &["-v"],
            Self::Capture => &["-h"],
            Self::Tet => &["--help"],
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn probes_only_query_help_or_version() {
        assert_eq!(Tool::Wsl.args(), &["--status"]);
        assert_eq!(Tool::Airflow.args(), &["--exec", "foamVersion"]);
        assert_eq!(Tool::Structure.args(), &["-v"]);
        assert_eq!(Tool::Capture.args(), &["-h"]);
        assert_eq!(Tool::Tet.args(), &["--help"]);
    }
}

//! Factorio と Mod のバージョン番号（`2.0.72` の形）。

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer};

/// `major.minor.patch` のバージョン。Factorio 本体も Mod もこの形を使う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Version {
    pub major: u16,
    pub minor: u16,
    pub patch: u16,
}

impl Version {
    pub const fn new(major: u16, minor: u16, patch: u16) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// Mod の対応を決めるメジャーバージョン（`2.1.25` なら `(2, 1)`）。
    pub const fn major_minor(self) -> (u16, u16) {
        (self.major, self.minor)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let s = std::borrow::Cow::<'de, str>::deserialize(deserializer)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

/// バージョン番号として読めなかった。
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("「{0}」はバージョン番号として読めません")]
pub struct ParseVersionError(String);

impl FromStr for Version {
    type Err = ParseVersionError;

    /// `2.0.72` のほか、`2.0` のように patch を省いた形も受け付ける（Mod の `factorio_version` がこの形）。
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseVersionError(s.to_owned());
        let mut parts = s.trim().split('.');
        let mut next = |required: bool| -> Result<u16, ParseVersionError> {
            match parts.next() {
                Some(p) => p.parse().map_err(|_| err()),
                None if required => Err(err()),
                None => Ok(0),
            }
        };
        let version = Self::new(next(true)?, next(true)?, next(false)?);
        if parts.next().is_some() {
            return Err(err());
        }
        Ok(version)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_display() {
        let v: Version = "2.0.72".parse().unwrap();
        assert_eq!(v, Version::new(2, 0, 72));
        assert_eq!(v.to_string(), "2.0.72");
    }

    #[test]
    fn patch_may_be_omitted() {
        assert_eq!("2.0".parse::<Version>().unwrap(), Version::new(2, 0, 0));
    }

    #[test]
    fn rejects_garbage() {
        for s in ["", "2", "2.x.1", "1.2.3.4", "-1.0.0"] {
            assert!(s.parse::<Version>().is_err(), "{s}");
        }
    }

    #[test]
    fn ordering_is_numeric() {
        let a: Version = "1.1.110".parse().unwrap();
        let b: Version = "2.0.9".parse().unwrap();
        let c: Version = "2.0.10".parse().unwrap();
        assert!(a < b && b < c);
    }
}

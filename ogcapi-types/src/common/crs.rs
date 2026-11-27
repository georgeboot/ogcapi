use std::{
    fmt,
    str::{self, FromStr},
};

use serde::{Deserialize, Serialize, de::Visitor};

/// Default CRS for coordinates without height
pub const OGC_CRS84: &str = "http://www.opengis.net/def/crs/OGC/1.3/CRS84";

/// Default CRS for coordinates with height
pub const OGC_CRS84H: &str = "http://www.opengis.net/def/crs/OGC/0/CRS84h";

/// OGC's register of CRS URIs, which a CRS is written in unless its authority keeps another.
const OGC_REGISTER: &str = "http://www.opengis.net/def/crs";

/// The path segments a CRS URI's authority, version and code follow, on any register.
const DEF_CRS: &str = "/def/crs/";

/// Coordinate Reference System (CRS)
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Crs {
    pub authority: Authority,
    pub version: String,
    pub code: String,
}

impl Crs {
    #[allow(
        clippy::needless_pass_by_value,
        reason = "This is a constructor, so passing by value is fine."
    )]
    pub fn new(authority: Authority, version: impl ToString, code: impl ToString) -> Self {
        Crs {
            authority,
            version: version.to_string(),
            code: code.to_string(),
        }
    }

    #[must_use]
    pub fn default2d() -> Self {
        Self::new(Authority::OGC, "1.3", "CRS84")
    }

    #[must_use]
    pub fn default3d() -> Self {
        Self::new(Authority::OGC, "0".to_string(), "CRS84h".to_string())
    }

    #[must_use]
    pub fn from_epsg(code: i32) -> Self {
        Crs::new(Authority::EPSG, "0", code)
    }

    #[must_use]
    pub fn from_srid(code: i32) -> Self {
        if code == 4326 {
            Crs::default2d()
        } else {
            Crs::new(Authority::EPSG, "0", code)
        }
    }

    #[must_use]
    pub fn to_urn(&self) -> String {
        format!(
            "urn:ogc:def:crs:{authority}:{version}:{code}",
            authority = self.authority,
            version = self.version,
            code = self.code
        )
    }

    #[must_use]
    pub fn to_epsg(&self) -> Option<Crs> {
        match self.authority {
            Authority::OGC => match self.code.as_str() {
                "CRS84h" => Some(Crs::new(Authority::EPSG, "0", "4979")),
                _ => None,
            },
            Authority::EPSG => Some(self.to_owned()),
            Authority::Other { .. } => None,
        }
    }

    #[must_use]
    pub fn as_epsg(&self) -> Option<i32> {
        match self.authority {
            Authority::OGC => match self.code.as_str() {
                "CRS84" => Some(4326),
                "CRS84h" => Some(4979),
                _ => {
                    log::error!("Unable to extract epsg code from `{self}`");
                    None
                }
            },
            Authority::EPSG => self.code.parse().ok(),
            Authority::Other { .. } => None,
        }
    }

    #[must_use]
    pub fn as_srid(&self) -> Option<i32> {
        match self.authority {
            Authority::OGC => match self.code.as_str() {
                "CRS84" => Some(4326),
                "CRS84h" => Some(4979),
                _ => {
                    log::error!("Unable to extract srid code from `{self}`");
                    None
                }
            },
            Authority::EPSG => self.code.parse().ok(),
            Authority::Other { .. } => None,
        }
    }

    /// "AUTHORITY:CODE", like "EPSG:25832"
    #[must_use]
    pub fn as_known_crs(&self) -> String {
        format!("{}:{}", self.authority, self.code)
    }
}

impl fmt::Display for Crs {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let register = match &self.authority {
            Authority::Other {
                register: Some(register),
                ..
            } => register.as_str(),
            _ => OGC_REGISTER,
        };
        write!(
            f,
            "{register}/{authority}/{version}/{code}",
            authority = self.authority,
            version = self.version,
            code = self.code
        )
    }
}

impl str::FromStr for Crs {
    type Err = String;

    /// Read a CRS from a URI, such as `http://www.opengis.net/def/crs/EPSG/0/4326` or one on
    /// another register like `https://example.org/def/crs/LOCAL/0/12`, a URN such as
    /// `urn:ogc:def:crs:EPSG::4326`, or `AUTHORITY:CODE`.
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = || format!("Unable to parse CRS from `{s}`!");
        let (register, parts): (Option<&str>, Vec<&str>) =
            if s.starts_with("http://") || s.starts_with("https://") {
                let at = s.find(DEF_CRS).ok_or_else(invalid)?;
                let register = &s[..at + DEF_CRS.len() - 1];
                (Some(register), s[at + DEF_CRS.len()..].split('/').collect())
            } else if let Some(rest) = s.strip_prefix("urn:ogc:def:crs:") {
                (None, rest.split(':').collect())
            } else {
                (None, s.split(':').collect())
            };
        let (authority, version, code) = match parts[..] {
            [authority, version, code] => (
                authority,
                if version.is_empty() { "0" } else { version },
                code,
            ),
            [authority, code] => (authority, "0", code),
            _ => return Err(invalid()),
        };
        if code.is_empty() {
            return Err(invalid());
        }
        let authority = match Authority::from_str(authority)? {
            // A CRS of another authority is written back on the register it was read from.
            // OGC's and EPSG's CRSs are always written on OGC's.
            Authority::Other { name, .. } => Authority::Other {
                name,
                register: register
                    .filter(|register| !is_ogc_register(register))
                    .map(str::to_string),
            },
            known => known,
        };
        Ok(Crs::new(authority, version, code))
    }
}

fn is_ogc_register(register: &str) -> bool {
    register
        .strip_prefix("https")
        .or_else(|| register.strip_prefix("http"))
        == OGC_REGISTER.strip_prefix("http")
}

struct StrVisitior;

impl Visitor<'_> for StrVisitior {
    type Value = Crs;

    fn expecting(&self, formatter: &mut fmt::Formatter) -> fmt::Result {
        formatter.write_str("a crs string")
    }

    fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
    where
        E: serde::de::Error,
    {
        match Crs::from_str(v) {
            Ok(crs) => Ok(crs),
            Err(e) => Err(E::custom(e)),
        }
    }
}

impl<'de> Deserialize<'de> for Crs {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        deserializer.deserialize_string(StrVisitior)
    }
}

impl Serialize for Crs {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        serializer.serialize_str(&self.to_string())
    }
}

/// CRS Authorities
#[derive(Serialize, Deserialize, Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Hash)]
pub enum Authority {
    OGC,
    EPSG,
    /// Any other authority, such as `ESRI`, or an organisation that defines CRSs of its own.
    Other {
        name: String,
        /// Where the authority's CRS URIs live, up to and including `/def/crs`, when that is
        /// not OGC's register, such as `https://example.org/def/crs`.
        register: Option<String>,
    },
}

impl fmt::Display for Authority {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Authority::OGC => write!(f, "OGC"),
            Authority::EPSG => write!(f, "EPSG"),
            Authority::Other { name, .. } => write!(f, "{name}"),
        }
    }
}

impl FromStr for Authority {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "OGC" => Ok(Authority::OGC),
            "EPSG" => Ok(Authority::EPSG),
            _ if !s.is_empty()
                && s.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.')) =>
            {
                Ok(Authority::Other {
                    name: s.to_string(),
                    register: None,
                })
            }
            _ => Err("Invalid crs authority!"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use crate::common::{Authority, Crs, OGC_CRS84};

    #[test]
    fn parse_crs() {
        let crs = Crs::from_str(OGC_CRS84).unwrap();
        assert_eq!(format!("{crs:#}"), OGC_CRS84);
    }

    #[test]
    fn serde_crs() {
        let original = format!("\"{OGC_CRS84}\"");
        let crs: Crs = serde_json::from_str(&original).unwrap();
        let crs_str = serde_json::to_string(&crs).unwrap();
        assert_eq!(crs_str, original);
    }

    #[test]
    fn from_epsg() {
        let code = 4979;
        let crs = Crs::from_epsg(code);
        assert_eq!(
            crs.to_string(),
            "http://www.opengis.net/def/crs/EPSG/0/4979".to_string()
        );

        let epsg = crs.as_epsg();
        assert_eq!(epsg, Some(code));
    }

    #[test]
    fn into_epsg() {
        let crs = Crs::from_epsg(4979);
        assert_eq!(
            crs.to_string(),
            "http://www.opengis.net/def/crs/EPSG/0/4979".to_string()
        );
    }

    #[test]
    fn to_epsg() {
        let crs = Crs::from_str("http://www.opengis.net/def/crs/EPSG/0/4979").unwrap();
        assert_eq!(crs.to_epsg(), Some(Crs::from_epsg(4979)));
    }

    #[test]
    fn an_https_uri_on_ogcs_register() {
        let crs = Crs::from_str("https://www.opengis.net/def/crs/EPSG/0/4979").unwrap();
        assert_eq!(crs, Crs::from_epsg(4979));
    }

    #[test]
    fn another_authority_on_its_own_register() {
        let uri = "https://example.org/def/crs/LOCAL/0/12";
        let crs = Crs::from_str(uri).unwrap();
        assert_eq!(
            crs.authority,
            Authority::Other {
                name: "LOCAL".to_string(),
                register: Some("https://example.org/def/crs".to_string()),
            }
        );
        assert_eq!(crs.to_string(), uri);
        assert_eq!(crs.as_known_crs(), "LOCAL:12");
        assert_eq!(crs.as_epsg(), None);
        assert_eq!(crs.to_epsg(), None);
    }

    #[test]
    fn a_register_under_a_path() {
        let uri = "https://example.org/registry/def/crs/LOCAL/1.0/12";
        assert_eq!(Crs::from_str(uri).unwrap().to_string(), uri);
    }

    #[test]
    fn another_authority_by_name() {
        let crs = Crs::from_str("ESRI:102100").unwrap();
        assert_eq!(crs.as_known_crs(), "ESRI:102100");
        assert_eq!(
            crs.to_string(),
            "http://www.opengis.net/def/crs/ESRI/0/102100"
        );
        assert_eq!(Crs::from_str("urn:ogc:def:crs:ESRI::102100").unwrap(), crs);
    }

    /// A collection lists every CRS it can answer in, and one the reader has never heard of must
    /// not make the whole document unreadable.
    #[test]
    fn serde_crs_of_another_authority() {
        let original = "[\"http://www.opengis.net/def/crs/OGC/1.3/CRS84\",\"https://example.org/def/crs/LOCAL/0/12\"]";
        let crs: Vec<Crs> = serde_json::from_str(original).unwrap();
        assert_eq!(serde_json::to_string(&crs).unwrap(), original);
    }

    #[test]
    fn not_a_crs() {
        for s in [
            "",
            "EPSG",
            "EPSG:",
            "https://example.org/crs/LOCAL/0/12",
            "https://example.org/def/crs/LOCAL/12/0/1",
            "a b:12",
        ] {
            assert!(Crs::from_str(s).is_err(), "{s}");
        }
    }
}

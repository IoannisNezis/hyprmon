use serde::{Deserialize, Serialize};
use std::fmt;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Monitor {
    pub name: String,
    pub description: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64,
    pub scale: f64,
    pub transform: u8,
    pub enabled: bool,
    pub primary: bool,
    pub available_modes: Vec<Mode>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: f64,
}

impl fmt::Display for Mode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{} @ {:.2} Hz", self.width, self.height, self.refresh_rate)
    }
}

impl PartialEq for Mode {
    fn eq(&self, other: &Self) -> bool {
        self.width == other.width
            && self.height == other.height
            && (self.refresh_rate * 100.0).round() as i64
                == (other.refresh_rate * 100.0).round() as i64
    }
}

impl Eq for Mode {}

/// Newtype wrapper for f64 values in pick lists (scale, refresh rate).
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct OrderedFloat(pub f64);

impl fmt::Display for OrderedFloat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.2}", self.0)
    }
}

impl PartialEq for OrderedFloat {
    fn eq(&self, other: &Self) -> bool {
        (self.0 * 100.0).round() as i64 == (other.0 * 100.0).round() as i64
    }
}

impl Eq for OrderedFloat {}

/// Display-friendly resolution pair for pick lists.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resolution {
    pub width: u32,
    pub height: u32,
}

impl fmt::Display for Resolution {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}x{}", self.width, self.height)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Transform {
    Normal,
    Rotate90,
    Rotate180,
    Rotate270,
    Flipped,
    FlippedRotate90,
    FlippedRotate180,
    FlippedRotate270,
}

impl Transform {
    pub const ALL: [Transform; 8] = [
        Transform::Normal,
        Transform::Rotate90,
        Transform::Rotate180,
        Transform::Rotate270,
        Transform::Flipped,
        Transform::FlippedRotate90,
        Transform::FlippedRotate180,
        Transform::FlippedRotate270,
    ];

    pub fn from_u8(v: u8) -> Self {
        match v {
            1 => Transform::Rotate90,
            2 => Transform::Rotate180,
            3 => Transform::Rotate270,
            4 => Transform::Flipped,
            5 => Transform::FlippedRotate90,
            6 => Transform::FlippedRotate180,
            7 => Transform::FlippedRotate270,
            _ => Transform::Normal,
        }
    }

    pub fn to_u8(self) -> u8 {
        match self {
            Transform::Normal => 0,
            Transform::Rotate90 => 1,
            Transform::Rotate180 => 2,
            Transform::Rotate270 => 3,
            Transform::Flipped => 4,
            Transform::FlippedRotate90 => 5,
            Transform::FlippedRotate180 => 6,
            Transform::FlippedRotate270 => 7,
        }
    }

    /// Whether this transform swaps width and height.
    pub fn swaps_dimensions(self) -> bool {
        matches!(
            self,
            Transform::Rotate90
                | Transform::Rotate270
                | Transform::FlippedRotate90
                | Transform::FlippedRotate270
        )
    }
}

impl fmt::Display for Transform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Transform::Normal => write!(f, "Normal"),
            Transform::Rotate90 => write!(f, "90°"),
            Transform::Rotate180 => write!(f, "180°"),
            Transform::Rotate270 => write!(f, "270°"),
            Transform::Flipped => write!(f, "Flipped"),
            Transform::FlippedRotate90 => write!(f, "Flipped 90°"),
            Transform::FlippedRotate180 => write!(f, "Flipped 180°"),
            Transform::FlippedRotate270 => write!(f, "Flipped 270°"),
        }
    }
}

impl Monitor {
    /// Effective pixel dimensions accounting for transform rotation.
    pub fn effective_size(&self) -> (u32, u32) {
        if Transform::from_u8(self.transform).swaps_dimensions() {
            (self.height, self.width)
        } else {
            (self.width, self.height)
        }
    }

    /// Deduplicated resolutions from available modes.
    pub fn unique_resolutions(&self) -> Vec<Resolution> {
        let mut resolutions: Vec<Resolution> = self
            .available_modes
            .iter()
            .map(|m| Resolution {
                width: m.width,
                height: m.height,
            })
            .collect();
        resolutions.dedup();
        // Also dedup non-adjacent duplicates
        let mut seen = Vec::new();
        resolutions.retain(|r| {
            if seen.contains(r) {
                false
            } else {
                seen.push(*r);
                true
            }
        });
        resolutions
    }

    /// Available refresh rates for a given resolution, deduplicated.
    pub fn rates_for_resolution(&self, width: u32, height: u32) -> Vec<OrderedFloat> {
        let mut rates: Vec<OrderedFloat> = self
            .available_modes
            .iter()
            .filter(|m| m.width == width && m.height == height)
            .map(|m| OrderedFloat(m.refresh_rate))
            .collect();
        rates.dedup();
        rates
    }

    /// Parse a monitor from hyprctl JSON output.
    pub fn from_hyprctl_json(value: &serde_json::Value) -> Result<Monitor, String> {
        let name = value["name"]
            .as_str()
            .ok_or("missing name")?
            .to_string();
        let description = value["description"]
            .as_str()
            .unwrap_or("")
            .to_string();
        let x = value["x"].as_i64().unwrap_or(0) as i32;
        let y = value["y"].as_i64().unwrap_or(0) as i32;
        let width = value["width"].as_u64().unwrap_or(1920) as u32;
        let height = value["height"].as_u64().unwrap_or(1080) as u32;
        let refresh_rate = value["refreshRate"].as_f64().unwrap_or(60.0);
        let scale = value["scale"].as_f64().unwrap_or(1.0);
        let transform = value["transform"].as_u64().unwrap_or(0) as u8;
        let disabled = value["disabled"].as_bool().unwrap_or(false);

        let mut available_modes = Vec::new();
        if let Some(modes) = value["availableModes"].as_array() {
            for mode_str in modes {
                if let Some(s) = mode_str.as_str() {
                    if let Some(mode) = parse_mode(s) {
                        // Deduplicate
                        if !available_modes.contains(&mode) {
                            available_modes.push(mode);
                        }
                    }
                }
            }
        }

        Ok(Monitor {
            name,
            description,
            x,
            y,
            width,
            height,
            refresh_rate,
            scale,
            transform,
            enabled: !disabled,
            primary: false,
            available_modes,
        })
    }
}

/// Parse a mode string like "1920x1080@60.03Hz".
fn parse_mode(s: &str) -> Option<Mode> {
    let s = s.trim_end_matches("Hz");
    let (res, rate) = s.split_once('@')?;
    let (w, h) = res.split_once('x')?;
    Some(Mode {
        width: w.parse().ok()?,
        height: h.parse().ok()?,
        refresh_rate: rate.parse().ok()?,
    })
}

//! Persistent settings. Stored on the data partition with a backup on the FAT boot
//! partition, so a corrupted data partition never costs you the Wi-Fi password.
use crate::{log, util};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Wifi {
    pub ssid: String,
    pub password: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
#[serde(default)]
pub struct Nas {
    pub path: String,
    pub username: String,
    pub password: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
pub struct Config {
    pub name: String,
    /// "landscape" or "portrait": how the frame hangs on the wall.
    pub orientation: String,
    /// Turn the picture by 180 degrees (frame mounted the other way up).
    pub flip: bool,
    /// Which Waveshare panel is attached; see panel_overlay().
    pub panel: String,
    pub country: String,
    pub wifi: Wifi,
    /// The last network that was really joined, however many wrong ones were entered since.
    /// Tried whenever `wifi` cannot be joined, so a typing error never strands a frame.
    pub wifi_previous: Wifi,
    pub nas: Nas,
    pub refresh_min: u32,
    pub refresh_max: u32,
    pub sync_minutes: u32,
    /// "auto" (fill unless too much would be cropped), "fill" or "fit".
    pub fit: String,
    /// Small line at the bottom: "both", "date", "place" or "off".
    pub caption: String,
    /// 32-byte key derived from the fleet password by the manager app, in hex.
    pub fleet_key: String,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            name: String::new(),
            orientation: "landscape".into(),
            flip: false,
            panel: "10_1_inch".into(),
            country: "GB".into(),
            wifi: Wifi::default(),
            wifi_previous: Wifi::default(),
            nas: Nas::default(),
            refresh_min: 20,
            refresh_max: 40,
            sync_minutes: 15,
            fit: "auto".into(),
            caption: "both".into(),
            fleet_key: String::new(),
        }
    }
}

/// config.txt line for each supported 10.1" DSI panel on a Pi 4 (two DSI lanes).
pub fn panel_overlay(panel: &str) -> Option<&'static str> {
    Some(match panel {
        "10_1_inch" => "dtoverlay=vc4-kms-dsi-waveshare-panel,10_1_inch",
        "10_1_inch_i2c1" => "dtoverlay=vc4-kms-dsi-waveshare-panel,10_1_inch,i2c1",
        "10_1_inch_a" => "dtoverlay=vc4-kms-dsi-waveshare-panel-v2,10_1_inch_a",
        "10_1_inch_b" => "dtoverlay=vc4-kms-dsi-waveshare-panel-v2,10_1_inch_b",
        "ili79600" => "dtoverlay=vc4-kms-dsi-ili79600-10-1inch",
        "hdmi" => "# HDMI monitor, no panel overlay",
        _ => return None,
    })
}

impl Config {
    pub fn nas_path(&self) -> String {
        if self.nas.path.trim().is_empty() {
            format!(r"\\10.10.1.254\photoframe\{}", self.orientation)
        } else {
            self.nas.path.trim().to_string()
        }
    }

    pub fn key(&self) -> [u8; 32] {
        util::unhex(&self.fleet_key).and_then(|v| v.try_into().ok()).unwrap_or([0; 32])
    }

    pub fn validate(&self) -> Result<(), String> {
        if !matches!(self.orientation.as_str(), "landscape" | "portrait") {
            return Err("orientation must be landscape or portrait".into());
        }
        if !matches!(self.fit.as_str(), "auto" | "fill" | "fit") {
            return Err("fit must be auto, fill or fit".into());
        }
        if !matches!(self.caption.as_str(), "both" | "date" | "place" | "off") {
            return Err("caption must be both, date, place or off".into());
        }
        if panel_overlay(&self.panel).is_none() {
            return Err(format!("unknown panel '{}'", self.panel));
        }
        if self.refresh_min < 3 || self.refresh_max > 86400 || self.refresh_min > self.refresh_max {
            return Err("refresh times must satisfy 3 <= min <= max <= 86400 seconds".into());
        }
        if !(1..=1440).contains(&self.sync_minutes) {
            return Err("sync interval must be 1 to 1440 minutes".into());
        }
        if self.country.len() != 2 || !self.country.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err("country must be a two-letter code such as GB".into());
        }
        if self.wifi.ssid.len() > 32 {
            return Err("the Wi-Fi name is longer than 32 bytes".into());
        }
        let p = self.wifi.password.len();
        if p != 0 && !(8..=63).contains(&p) {
            return Err("a WPA password has 8 to 63 characters".into());
        }
        let n = self.nas_path();
        if !n.starts_with('/') && crate::smb::parse_unc(&n).is_none() {
            return Err(r"NAS path must look like \\server\share\folder".into());
        }
        if util::unhex(&self.fleet_key).map(|k| k.len()) != Some(32) {
            return Err("fleet key is missing".into());
        }
        Ok(())
    }

    /// Apply a partial JSON change. Unknown keys are rejected so typos do not go unnoticed.
    pub fn merged(&self, change: &Value) -> Result<Config, String> {
        fn merge(base: &mut Value, ch: &Value, at: &str) -> Result<(), String> {
            let (Some(b), Some(c)) = (base.as_object_mut(), ch.as_object()) else {
                return Err(format!("{at}: expected an object"));
            };
            for (k, v) in c {
                let slot = b.get_mut(k).ok_or_else(|| format!("unknown setting '{at}{k}'"))?;
                if slot.is_object() {
                    merge(slot, v, &format!("{k}."))?;
                } else {
                    *slot = v.clone();
                }
            }
            Ok(())
        }
        let mut v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        merge(&mut v, change, "")?;
        let new: Config = serde_json::from_value(v).map_err(|e| e.to_string())?;
        new.validate()?;
        Ok(new)
    }

    /// For the manager app: everything except the secrets.
    pub fn public_json(&self) -> Value {
        let mut v = serde_json::to_value(self).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("fleet_key");
        o.remove("wifi_previous");
        o["wifi"].as_object_mut().unwrap().remove("password");
        o["nas"].as_object_mut().unwrap().remove("password");
        o["nas"]["path"] = self.nas_path().into();
        v
    }
}

pub struct Store {
    data: PathBuf,
}

const BACKUP: &str = "frame-config.json";
/// Written by the manager app onto the SD card.
const SETUP: &str = "frame-setup.json";

impl Store {
    pub fn new(data: &Path) -> Self {
        Store { data: data.to_path_buf() }
    }

    fn main(&self) -> PathBuf {
        self.data.join("config.json")
    }

    pub fn load(&self) -> Config {
        let parse = |p: &Path| -> Option<Config> {
            serde_json::from_slice(&std::fs::read(p).ok()?)
                .map_err(|e| log!("{}: {e}", p.display())).ok()
        };
        let mut cfg = parse(&self.main());
        let r = crate::ota::with_boot(|boot| {
            if cfg.is_none() {
                cfg = parse(&boot.join(BACKUP));
                if cfg.is_some() {
                    log!("settings restored from the boot partition");
                }
            }
            let setup = boot.join(SETUP);
            if let Ok(raw) = std::fs::read(&setup) {
                // Notepad and .NET may add a byte order mark.
                let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw);
                let base = cfg.clone().unwrap_or_default();
                match serde_json::from_slice::<Value>(raw).map_err(|e| e.to_string())
                    .and_then(|v| base.merged(&v))
                {
                    Ok(c) => {
                        log!("imported {SETUP} from the SD card");
                        self.write(&c, boot)?;
                        cfg = Some(c);
                        std::fs::remove_file(&setup)?;
                    }
                    Err(e) => {
                        log!("{SETUP} rejected: {e}");
                        std::fs::write(boot.join("frame-setup-error.txt"), e)?;
                    }
                }
            }
            Ok(())
        });
        if let Err(e) = r {
            log!("boot partition: {e}");
        }
        cfg.unwrap_or_default()
    }

    fn write(&self, c: &Config, boot: &Path) -> std::io::Result<()> {
        let j = serde_json::to_vec_pretty(c)?;
        util::write_atomic(&self.main(), &j)?;
        util::write_atomic(&boot.join(BACKUP), &j)
    }

    pub fn save(&self, c: &Config) -> std::io::Result<()> {
        crate::ota::with_boot(|b| self.write(c, b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn base() -> Config {
        Config { fleet_key: "11".repeat(32), ..Default::default() }
    }

    #[test]
    fn defaults_match_the_specification() {
        let mut c = base();
        assert_eq!((c.refresh_min, c.refresh_max), (20, 40));
        assert_eq!(c.nas_path(), r"\\10.10.1.254\photoframe\landscape");
        c.orientation = "portrait".into();
        assert_eq!(c.nas_path(), r"\\10.10.1.254\photoframe\portrait");
    }

    #[test]
    fn partial_changes_keep_the_rest() {
        let c = base().merged(&json!({"wifi": {"ssid": "A", "password": "12345678"}})).unwrap();
        let d = c.merged(&json!({"wifi": {"ssid": "B"}, "refresh_max": 60})).unwrap();
        assert_eq!((d.wifi.ssid.as_str(), d.wifi.password.as_str()), ("B", "12345678"));
        assert_eq!((d.refresh_min, d.refresh_max), (20, 60));
    }

    #[test]
    fn bad_values_are_rejected() {
        for bad in [json!({"refresh_min": 50}), json!({"refresh_mim": 5}), json!({"wifi": {"password": "short"}}),
                    json!({"nas": {"path": "10.10.1.254/x"}}), json!({"panel": "nope"}), json!({"wifi": 3})] {
            assert!(base().merged(&bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn secrets_never_leave_the_frame() {
        let mut c = base();
        c.wifi.password = "wifisecret".into();
        c.nas.password = "nassecret".into();
        c.wifi_previous.password = "oldsecret".into();
        let s = c.public_json().to_string();
        assert!(!s.contains("secret") && !s.contains("1111"));
    }
}

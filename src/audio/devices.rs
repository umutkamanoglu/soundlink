use cpal::traits::{DeviceTrait, HostTrait};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub is_virtual: bool,
    pub default_sample_rate: u32,
    pub channels: u16,
}

#[derive(Debug, Clone, Default)]
pub struct DeviceInventory {
    pub outputs: Vec<AudioDeviceInfo>,
    pub inputs: Vec<AudioDeviceInfo>,
}

impl DeviceInventory {
    pub fn has_virtual_cable(&self) -> bool {
        self.outputs.iter().any(|d| d.is_virtual)
    }

    pub fn first_virtual_output(&self) -> Option<&AudioDeviceInfo> {
        self.outputs
            .iter()
            .find(|d| d.name.to_lowercase().contains("cable input"))
            .or_else(|| self.outputs.iter().find(|d| d.is_virtual))
    }
}

pub fn is_virtual_audio_device_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.contains("cable input")
        || lower.contains("vb-audio")
        || lower.contains("voicemeeter")
        || lower.contains("virtual audio")
        || lower.contains("virtual cable")
        || lower.contains("blackhole")
        || lower.contains("vbcable")
}

pub fn enumerate_devices() -> DeviceInventory {
    let host = cpal::default_host();
    let default_out_name = host
        .default_output_device()
        .and_then(|d| d.name().ok());
    let default_in_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());

    let mut outputs = Vec::new();
    if let Ok(devs) = host.output_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                let (sr, ch) = dev
                    .default_output_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((48_000, 2));
                outputs.push(AudioDeviceInfo {
                    is_default: default_out_name.as_deref() == Some(name.as_str()),
                    is_virtual: is_virtual_audio_device_name(&name),
                    name,
                    default_sample_rate: sr,
                    channels: ch,
                });
            }
        }
    }

    let mut inputs = Vec::new();
    if let Ok(devs) = host.input_devices() {
        for dev in devs {
            if let Ok(name) = dev.name() {
                let (sr, ch) = dev
                    .default_input_config()
                    .map(|c| (c.sample_rate().0, c.channels()))
                    .unwrap_or((48_000, 1));
                inputs.push(AudioDeviceInfo {
                    is_default: default_in_name.as_deref() == Some(name.as_str()),
                    is_virtual: is_virtual_audio_device_name(&name),
                    name,
                    default_sample_rate: sr,
                    channels: ch,
                });
            }
        }
    }

    DeviceInventory { outputs, inputs }
}

pub fn find_output_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(target) = name {
        if let Ok(mut devs) = host.output_devices() {
            if let Some(found) = devs.find(|d| d.name().ok().as_deref() == Some(target)) {
                return Some(found);
            }
        }
    }
    host.default_output_device()
}

pub fn find_input_device(name: Option<&str>) -> Option<cpal::Device> {
    let host = cpal::default_host();
    if let Some(target) = name {
        if let Ok(mut devs) = host.input_devices() {
            if let Some(found) = devs.find(|d| d.name().ok().as_deref() == Some(target)) {
                return Some(found);
            }
        }
    }
    host.default_input_device()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_cable_detection_works() {
        assert!(is_virtual_audio_device_name("CABLE Input (VB-Audio Virtual Cable)"));
        assert!(is_virtual_audio_device_name("VoiceMeeter Input (VB-Audio VoiceMeeter VAIO)"));
        assert!(!is_virtual_audio_device_name("Speaker (Realtek(R) Audio)"));

        let inv = DeviceInventory {
            outputs: vec![
                AudioDeviceInfo {
                    name: "Speaker (Realtek)".into(),
                    is_default: true,
                    is_virtual: false,
                    default_sample_rate: 48_000,
                    channels: 2,
                },
                AudioDeviceInfo {
                    name: "CABLE Input (VB-Audio Virtual Cable)".into(),
                    is_default: false,
                    is_virtual: true,
                    default_sample_rate: 48_000,
                    channels: 2,
                },
            ],
            inputs: vec![],
        };
        assert!(inv.has_virtual_cable());
        assert_eq!(
            inv.first_virtual_output().map(|d| d.name.as_str()),
            Some("CABLE Input (VB-Audio Virtual Cable)")
        );
    }
}

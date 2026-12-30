//! The physical device is a separate output. Only Windows and the driver
//! can set persistent effects visible to another camera client.
use std::fmt::Write;

pub fn settings(id: Option<&str>) -> String {
    let mut uri = "ms-settings:camera".to_owned();
    if let Some(id) = id.filter(|id| !id.is_empty() && id.len() <= 1024 && !id.contains('\0')) {
        uri.push_str("?cameraId=");
        for b in id.bytes() {
            if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
                uri.push(b as char);
            } else {
                let _ = write!(uri, "%{b:02X}");
            }
        }
    }
    uri
}

/// KSCAMERA_EXTENDEDPROP_HEADER, with an optional capability payload.
/// An unknown or incomplete reply must never be reported as active blur.
pub fn blur(data: &[u8]) -> Option<bool> {
    let word = |offset: usize| {
        Some(u32::from_le_bytes(
            data.get(offset..offset + 4)?.try_into().ok()?,
        ))
    };
    let size = word(8)? as usize;
    if word(0)? != 1
        || word(4)? != u32::MAX
        || !(32..=data.len()).contains(&size)
        || word(12)? != 0
        || word(24)? & 1 == 0
    {
        return None;
    }
    Some(word(16)? & 1 != 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_only_launches_the_local_windows_page() {
        assert_eq!(settings(None), "ms-settings:camera");
        assert_eq!(settings(Some("x\0y")), "ms-settings:camera");
        assert_eq!(
            settings(Some(r"\?#cam&next=ó")),
            "ms-settings:camera?cameraId=%5C%3F%23cam%26next%3D%C3%B3"
        );
    }
    #[test]
    fn capability_is_distinct_from_activation() {
        let mut data = [0u8; 40];
        data[0] = 1;
        data[4..8].fill(255);
        data[8] = 40;
        data[24] = 2;
        assert_eq!(blur(&data), None);
        data[24] = 3;
        assert_eq!(blur(&data), Some(false));
        data[16] = 1;
        assert_eq!(blur(&data), Some(true));
        for n in 0..40 {
            assert_eq!(blur(&data[..n]), None);
        }
        data[12] = 1;
        assert_eq!(blur(&data), None);
    }
}

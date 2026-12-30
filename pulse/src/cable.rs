//! One standard cable can expose two render endpoints. Count device instances
//! separately so that a second pin never triggers another driver installation.
#[derive(Default, Debug, Clone, Copy)]
pub struct Inventory {
    pub instances: u32,
    pub render: u32,
    pub capture: u32,
    pub extra: u32,
    pub other: bool,
    pub default: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Absent,
    Ready,
    Review,
    Default,
}

impl Route {
    pub fn code(self) -> &'static str {
        match self {
            Self::Absent => "ABSENT",
            Self::Ready => "READY",
            Self::Review => "REVIEW",
            Self::Default => "DEFAULT",
        }
    }
}

impl Inventory {
    pub fn route(self) -> Route {
        if self.default {
            return Route::Default;
        }
        if self.other {
            return Route::Review;
        }
        match (self.instances, self.render, self.capture, self.extra) {
            (0, 0, 0, 0) => Route::Absent,
            (1, 1, 1, 0..=1) => Route::Ready,
            _ => Route::Review,
        }
    }
    pub fn endpoint(&mut self, pin: Option<Pin>) {
        match pin {
            Some(Pin::Send) => self.render += 1,
            Some(Pin::Mic) => self.capture += 1,
            Some(Pin::Extra) => self.extra += 1,
            None => self.other = true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pin {
    Send,
    Mic,
    Extra,
}
impl Pin {
    // The caller first verifies the underlying adapter. Prefer the device
    // description when Windows keeps it after a friendly-name change.
    pub fn identify(render: bool, description: &str, name: &str) -> Option<Self> {
        let classify = |s: &str| {
            let s = s.trim();
            if !render
                && ["CABLE Output", "Pulse"]
                    .iter()
                    .any(|v| s.eq_ignore_ascii_case(v))
            {
                Some(Self::Mic)
            } else if render
                && ["CABLE Input", "Pulse Link"]
                    .iter()
                    .any(|v| s.eq_ignore_ascii_case(v))
            {
                Some(Self::Send)
            } else if render && s.eq_ignore_ascii_case("CABLE In 16 Ch") {
                Some(Self::Extra)
            } else {
                None
            }
        };
        let original = classify(description);
        let label = classify(
            name.strip_suffix(" (VB-Audio Virtual Cable)")
                .unwrap_or(name),
        );
        match (original, label) {
            (Some(a), Some(b)) if a != b => None,
            _ => original.or(label),
        }
    }
}

pub fn properties_uri(id: &str) -> Option<String> {
    // The opaque value comes only from IMMDevice::GetId, never from CLI input.
    // Fall back to the sound list if Windows changes its identifier format.
    if id.is_empty()
        || id.len() > 160
        || !id
            .bytes()
            .all(|c| c.is_ascii_hexdigit() || b"{}.-".contains(&c))
    {
        return None;
    }
    Some(format!("ms-settings:sound-properties?endpointId={id}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn current_package_means_three_endpoints_and_one_cable() {
        let mut state = Inventory {
            instances: 1,
            ..Default::default()
        };
        state.endpoint(Pin::identify(
            true,
            "",
            "CABLE Input (VB-Audio Virtual Cable)",
        ));
        state.endpoint(Pin::identify(
            false,
            "",
            "CABLE Output (VB-Audio Virtual Cable)",
        ));
        assert_eq!(state.route(), Route::Ready);
        state.endpoint(Pin::identify(
            true,
            "",
            "CABLE In 16 Ch (VB-Audio Virtual Cable)",
        ));
        assert_eq!(state.route(), Route::Ready);
        state.default = true;
        assert_eq!(state.route(), Route::Default);
    }
    #[test]
    fn disabled_duplicate_renamed_or_partial_is_never_absent() {
        assert_eq!(Inventory::default().route(), Route::Absent);
        let mut state = Inventory {
            instances: 1,
            ..Default::default()
        };
        assert_eq!(state.route(), Route::Review);
        state.render = 1;
        assert_eq!(state.route(), Route::Review);
        state.instances = 2;
        state.capture = 1;
        assert_eq!(state.route(), Route::Review);
        state.instances = 1;
        state.endpoint(Pin::identify(
            true,
            "",
            "CABLE Input (VB-Audio Virtual Cable)",
        ));
        assert_eq!(state.route(), Route::Review);
        let mut state = Inventory::default();
        state.endpoint(Pin::identify(true, "", "Renamed"));
        assert_eq!(state.route(), Route::Review);
    }
}

#[test]
fn aliases_respect_direction_and_conflicting_labels_are_refused() {
    assert_eq!(
        Pin::identify(false, "", "Pulse (VB-Audio Virtual Cable)"),
        Some(Pin::Mic)
    );
    assert_eq!(
        Pin::identify(true, "CABLE Input", "Pulse Link"),
        Some(Pin::Send)
    );
    assert_eq!(Pin::identify(true, "CABLE In 16 Ch", "Pulse Link"), None);
    assert_eq!(Pin::identify(true, "", "Pulse"), None);
    assert_eq!(Pin::identify(false, "", "Pulse Link"), None);
    assert!(properties_uri("{0.0.0.00000000}.{00000000-0000-0000-0000-000000000000}").is_some());
    for id in ["", "&extra", "file:///abc", "%20", "?abc", "one two"] {
        assert!(properties_uri(id).is_none());
    }
}

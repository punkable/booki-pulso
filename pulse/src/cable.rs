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
    pub fn endpoint(&mut self, render: bool, name: &str) {
        if render && name.eq_ignore_ascii_case("CABLE Input (VB-Audio Virtual Cable)") {
            self.render += 1;
        } else if render && name.eq_ignore_ascii_case("CABLE In 16 Ch (VB-Audio Virtual Cable)") {
            self.extra += 1;
        } else if !render && name.eq_ignore_ascii_case("CABLE Output (VB-Audio Virtual Cable)") {
            self.capture += 1;
        } else {
            self.other = true;
        }
    }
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
        state.endpoint(true, "CABLE Input (VB-Audio Virtual Cable)");
        state.endpoint(false, "CABLE Output (VB-Audio Virtual Cable)");
        assert_eq!(state.route(), Route::Ready);
        state.endpoint(true, "CABLE In 16 Ch (VB-Audio Virtual Cable)");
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
        state.endpoint(true, "CABLE Input (VB-Audio Virtual Cable)");
        assert_eq!(state.route(), Route::Review);
        let mut state = Inventory::default();
        state.endpoint(true, "Renamed");
        assert_eq!(state.route(), Route::Review);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Start,
    Stop,
    Restart,
    Manual,
    Automatic,
}

impl Action {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "--service-start" => Some(Self::Start),
            "--service-stop" => Some(Self::Stop),
            "--service-restart" => Some(Self::Restart),
            "--service-manual" => Some(Self::Manual),
            "--service-automatic" => Some(Self::Automatic),
            _ => None,
        }
    }

    pub fn argument(self) -> &'static str {
        match self {
            Self::Start => "--service-start",
            Self::Stop => "--service-stop",
            Self::Restart => "--service-restart",
            Self::Manual => "--service-manual",
            Self::Automatic => "--service-automatic",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Missing,
    Unknown,
    Stopped,
    Starting,
    Running,
    Stopping,
    Other,
}

impl State {
    pub fn label(self) -> &'static str {
        match self {
            Self::Missing => "OpenSSH Server is not installed",
            Self::Unknown => "Service status unavailable",
            Self::Stopped => "SSH is stopped",
            Self::Starting => "SSH is starting",
            Self::Running => "SSH service is running",
            Self::Stopping => "SSH is stopping",
            Self::Other => "SSH service is in another state",
        }
    }

    pub fn allows(self, action: Action) -> bool {
        match action {
            Action::Start => self == Self::Stopped,
            Action::Stop | Action::Restart => self == Self::Running,
            Action::Manual | Action::Automatic => {
                matches!(self, Self::Stopped | Self::Running)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_or_unavailable_states_cannot_mutate() {
        for state in [
            State::Missing,
            State::Unknown,
            State::Starting,
            State::Stopping,
            State::Other,
        ] {
            for action in [
                Action::Start,
                Action::Stop,
                Action::Restart,
                Action::Manual,
                Action::Automatic,
            ] {
                assert!(!state.allows(action));
            }
        }
    }

    #[test]
    fn stable_states_offer_only_valid_actions() {
        assert!(State::Stopped.allows(Action::Start));
        assert!(!State::Stopped.allows(Action::Stop));
        assert!(State::Running.allows(Action::Stop));
        assert!(State::Running.allows(Action::Restart));
        assert!(!State::Running.allows(Action::Start));
        assert!(State::Running.allows(Action::Manual));
        assert!(State::Stopped.allows(Action::Automatic));
    }

    #[test]
    fn elevated_arguments_are_a_closed_allowlist() {
        for action in [
            Action::Start,
            Action::Stop,
            Action::Restart,
            Action::Manual,
            Action::Automatic,
        ] {
            assert_eq!(Action::parse(action.argument()), Some(action));
        }
        assert_eq!(Action::parse("--service-delete"), None);
        assert_eq!(Action::parse("cmd.exe"), None);
    }
}

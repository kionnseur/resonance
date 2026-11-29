#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ResizeAction {
    Suspend,
    Unchanged,
    Reconfigure,
}

pub(crate) fn resize_action(
    current_width: u32,
    current_height: u32,
    new_width: u32,
    new_height: u32,
    surface_ready: bool,
) -> ResizeAction {
    if new_width == 0 || new_height == 0 {
        return ResizeAction::Suspend;
    }

    if !surface_ready || current_width != new_width || current_height != new_height {
        return ResizeAction::Reconfigure;
    }

    ResizeAction::Unchanged
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_width_suspends_rendering() {
        let action = resize_action(1280, 720, 0, 720, true);

        assert_eq!(action, ResizeAction::Suspend);
    }

    #[test]
    fn zero_height_suspends_rendering() {
        let action = resize_action(1280, 720, 1280, 0, true);

        assert_eq!(action, ResizeAction::Suspend);
    }

    #[test]
    fn minimized_window_suspends_rendering() {
        let action = resize_action(1280, 720, 0, 0, true);

        assert_eq!(action, ResizeAction::Suspend);
    }

    #[test]
    fn identical_dimensions_do_not_reconfigure() {
        let action = resize_action(1280, 720, 1280, 720, true);

        assert_eq!(action, ResizeAction::Unchanged);
    }

    #[test]
    fn width_change_requires_reconfiguration() {
        let action = resize_action(1280, 720, 1920, 720, true);

        assert_eq!(action, ResizeAction::Reconfigure);
    }

    #[test]
    fn height_change_requires_reconfiguration() {
        let action = resize_action(1280, 720, 1280, 1080, true);

        assert_eq!(action, ResizeAction::Reconfigure);
    }

    #[test]
    fn both_dimensions_can_change() {
        let action = resize_action(1280, 720, 1920, 1080, true);

        assert_eq!(action, ResizeAction::Reconfigure);
    }

    #[test]
    fn restored_window_requires_reconfiguration() {
        let action = resize_action(1280, 720, 1280, 720, false);

        assert_eq!(action, ResizeAction::Reconfigure);
    }

    #[test]
    fn zero_dimensions_take_priority_over_changes() {
        let action = resize_action(1280, 720, 0, 1080, false);

        assert_eq!(action, ResizeAction::Suspend);
    }

    #[test]
    fn smallest_nonzero_dimensions_are_accepted() {
        let action = resize_action(1280, 720, 1, 1, true);

        assert_eq!(action, ResizeAction::Reconfigure);
    }
}

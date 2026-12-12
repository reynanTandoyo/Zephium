//! Fork (T-787): the bounded requests behind the site settings camera and
//! microphone chooser.

use std::sync::mpsc::{sync_channel, Receiver};

use zephium_core::media_devices::{DeviceLabel, MediaDeviceKind};
use zephium_core::permissions::PageOrigin;
use zephium_ipc::SiteMediaDevicesView;

use super::{finish_unprocessed_command, Handle, TryPushError};
use crate::{Command, ShutdownOutcome};

/// The label a chooser sent, or None for the automatic choice. Anything
/// that is not one valid label is refused whole.
fn chosen_label(label: Option<&str>) -> Result<Option<DeviceLabel>, ()> {
    match label {
        None => Ok(None),
        Some(label) => DeviceLabel::parse(label).map(Some).ok_or(()),
    }
}

impl Handle {
    /// One site's chosen devices in the focused profile; None when the
    /// browser could not answer.
    pub fn site_media_devices(&self, origin: PageOrigin) -> Receiver<Option<SiteMediaDevicesView>> {
        let (reply, receiver) = sync_channel(1);
        if let Err(
            TryPushError::Full(command)
            | TryPushError::Sealed(command)
            | TryPushError::Closed(command),
        ) = self
            .queue
            .try_push(Command::SiteMediaDevices { origin, reply })
        {
            finish_unprocessed_command(command, ShutdownOutcome::Unclean);
        }
        receiver
    }

    /// Chooses the camera or microphone `origin` uses in the focused
    /// profile, or with None goes back to the automatic choice. Answers
    /// false when the label is not valid or the choice was not kept.
    pub fn set_site_media_device(
        &self,
        origin: PageOrigin,
        kind: MediaDeviceKind,
        label: Option<&str>,
    ) -> Receiver<bool> {
        let (reply, receiver) = sync_channel(1);
        let Ok(label) = chosen_label(label) else {
            let _ = reply.try_send(false);
            return receiver;
        };
        if let Err(
            TryPushError::Full(command)
            | TryPushError::Sealed(command)
            | TryPushError::Closed(command),
        ) = self.queue.try_push(Command::SetSiteMediaDevice {
            origin,
            kind,
            label,
            reply,
        }) {
            finish_unprocessed_command(command, ShutdownOutcome::Unclean);
        }
        receiver
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actor::CommandQueue;

    fn origin() -> PageOrigin {
        PageOrigin::parse_exact("https://meet.example").unwrap()
    }

    #[test]
    fn a_chosen_label_is_bounded() {
        assert_eq!(chosen_label(None), Ok(None));
        assert_eq!(chosen_label(Some("Front")), Ok(DeviceLabel::parse("Front")));
        assert_eq!(chosen_label(Some("")), Err(()));
        assert_eq!(chosen_label(Some(" Front")), Err(()));
        assert_eq!(chosen_label(Some(&"x".repeat(129))), Err(()));
        assert_eq!(chosen_label(Some("a\u{7}")), Err(()));
    }

    #[test]
    fn an_invalid_label_is_refused_before_the_actor() {
        let queue = CommandQueue::new();
        let handle = Handle::new(queue.clone());
        let answer = handle.set_site_media_device(origin(), MediaDeviceKind::Camera, Some(""));
        assert_eq!(answer.try_recv(), Ok(false));
        assert!(queue.try_recv().is_none());
    }

    #[test]
    fn requests_reach_the_actor_and_a_closed_actor_answers_at_once() {
        let queue = CommandQueue::new();
        let handle = Handle::new(queue.clone());
        let _view = handle.site_media_devices(origin());
        assert!(matches!(
            queue.try_recv(),
            Some(Command::SiteMediaDevices { .. })
        ));
        let _set =
            handle.set_site_media_device(origin(), MediaDeviceKind::Microphone, Some("Headset"));
        match queue.try_recv() {
            Some(Command::SetSiteMediaDevice { kind, label, .. }) => {
                assert_eq!(kind, MediaDeviceKind::Microphone);
                assert_eq!(label, DeviceLabel::parse("Headset"));
            }
            _ => panic!("the choice must reach the actor"),
        }
        drop(queue.close_and_drain());
        assert_eq!(handle.site_media_devices(origin()).try_recv(), Ok(None));
        assert_eq!(
            handle
                .set_site_media_device(origin(), MediaDeviceKind::Camera, None)
                .try_recv(),
            Ok(false)
        );
    }
}

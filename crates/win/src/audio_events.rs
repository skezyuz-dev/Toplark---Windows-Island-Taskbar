//! Core Audio callbacks. They run on Windows' threads, so each only posts a message.
use crate::audio::{Msg, OURS};
use std::sync::mpsc::Sender;
use windows::core::{implement, Ref, Result, BOOL, GUID, PCWSTR};
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl};
use windows::Win32::Media::Audio::*;

#[implement(IAudioEndpointVolumeCallback)]
pub struct OnVolume {
    pub tx: Sender<Msg>,
    pub mic: bool,
}
impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, n: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        // SAFETY: valid for the duration of the callback.
        if let Some(n) = unsafe { n.as_ref() } {
            let _ = self.tx.send(Msg::VolumeChanged { mic: self.mic, volume: n.fMasterVolume, muted: n.bMuted.as_bool(), ours: n.guidEventContext == OURS });
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
pub struct OnDevices(pub Sender<Msg>);
impl IMMNotificationClient_Impl for OnDevices_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        let _ = self.0.send(Msg::Devices);
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Msg::Devices);
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        let _ = self.0.send(Msg::Devices);
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if role == eConsole {
            let _ = self.0.send(Msg::Devices);
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

#[implement(IAudioSessionNotification)]
pub struct OnNewSession(pub Sender<Msg>);
impl IAudioSessionNotification_Impl for OnNewSession_Impl {
    fn OnSessionCreated(&self, _: Ref<IAudioSessionControl>) -> Result<()> {
        let _ = self.0.send(Msg::Sessions);
        Ok(())
    }
}

#[implement(IAudioSessionEvents)]
pub struct OnSession(pub Sender<Msg>);
impl IAudioSessionEvents_Impl for OnSession_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> Result<()> {
        let _ = self.0.send(Msg::Sessions);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, _: AudioSessionState) -> Result<()> {
        let _ = self.0.send(Msg::Sessions);
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> Result<()> {
        let _ = self.0.send(Msg::Sessions);
        Ok(())
    }
}

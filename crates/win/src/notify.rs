//! Copies Windows' notifications to the ledge, if Windows lets us read them.
use crate::ctx::Ctx;
use crate::media::read_stream;
use crate::util::*;
use toplark_gfx::Image;
use toplark_model::{Action, Notification, Update};
use std::collections::HashSet;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::Foundation::{Size, TypedEventHandler};
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};

/// Set on the ids of mirrored notifications, so they never meet ids made up elsewhere.
pub const MIRRORED: u64 = 1 << 40;

pub enum Msg {
    Changed,
    Remove(u64),
    RemoveAll,
    Config,
    Quit,
}

pub fn run(ctx: Arc<Ctx>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let _com = Com::mta();
    while !ctx.cfg().notifications.mirror {
        match rx.recv() {
            Ok(Msg::Quit) | Err(_) => return,
            Ok(_) => {}
        }
    }
    let Ok(l) = UserNotificationListener::Current() else { return };
    if wait(l.RequestAccessAsync(), 300.) != Some(UserNotificationListenerAccessStatus::Allowed) {
        return;
    }
    let t = tx.clone();
    // Programs without a package identity usually do not get this event; watch the database file instead.
    let events = l
        .NotificationChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Msg::Changed);
            Ok(())
        }))
        .is_ok();
    let watching = events || watch_database(tx);
    let mut seen: HashSet<u32> = HashSet::new();
    let mut first = true;
    loop {
        if ctx.cfg().notifications.mirror {
            let Some(all) = wait(l.GetNotificationsAsync(NotificationKinds::Toast), 5.) else { return };
            let mut ids = HashSet::new();
            let mut fresh = vec![];
            for n in all {
                let Ok(id) = n.Id() else { continue };
                ids.insert(id);
                if !seen.contains(&id) {
                    fresh.extend(convert(&n, id));
                }
            }
            seen = ids;
            fresh.sort_by_key(|n| n.time);
            if first {
                // What was already in the notification centre is history, not news.
                fresh.reverse();
                if !fresh.is_empty() {
                    ctx.tx.send(Update::Notifications(fresh));
                }
            } else {
                fresh.into_iter().for_each(|n| ctx.tx.send(Update::Notify(n)));
            }
            first = false;
        }
        match rx.recv_timeout(Duration::from_secs(match (events, watching) { (true, _) => 300, (_, true) => 15, _ => 3 })) {
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Msg::Remove(id)) if id & MIRRORED != 0 => {
                let _ = l.RemoveNotification(id as u32);
            }
            Ok(Msg::RemoveAll) => {
                for id in &seen {
                    let _ = l.RemoveNotification(*id);
                }
            }
            Ok(Msg::Changed) => {
                // One toast causes several writes.
                std::thread::sleep(Duration::from_millis(120));
                while let Ok(Msg::Changed) = rx.try_recv() {}
            }
            _ => {}
        }
    }
}

fn convert(n: &UserNotification, id: u32) -> Option<Notification> {
    let v = n.Notification().ok()?.Visual().ok()?;
    let b = v.GetBinding(&KnownNotificationBindings::ToastGeneric().ok()?).ok()?;
    let mut lines = b.GetTextElements().ok()?.into_iter().filter_map(|t| Some(t.Text().ok()?.to_string())).filter(|t| !t.trim().is_empty());
    let title = lines.next()?;
    let body = lines.collect::<Vec<_>>().join("\n");
    let info = n.AppInfo().ok();
    let show = info.as_ref().and_then(|i| i.DisplayInfo().ok());
    let icon = show.as_ref().and_then(|d| d.GetLogo(Size { Width: 48., Height: 48. }).ok()).and_then(|r| Image::decode(&read_stream(&r.into())?, 64));
    let stamp = n.CreationTime().map(|t| t.UniversalTime).unwrap_or(0);
    let time = chrono::DateTime::from_timestamp(stamp / 10_000_000 - 11_644_473_600, 0).unwrap_or_default().with_timezone(&chrono::Local);
    Some(Notification {
        id: MIRRORED | id as u64,
        app: show.and_then(|d| d.DisplayName().ok()).map(|s| s.to_string()).unwrap_or_default(),
        icon,
        title,
        body,
        time,
        action: info.and_then(|i| i.AppUserModelId().ok()).map(|a| Action::Launch(a.to_string())),
    })
}

/// Pings when the notification store on disk changes. False when it cannot be watched.
fn watch_database(tx: Sender<Msg>) -> bool {
    use windows::core::HSTRING;
    use windows::Win32::Storage::FileSystem::*;
    use windows::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    let Some(dir) = std::env::var_os("LOCALAPPDATA").map(|l| std::path::Path::new(&l).join("Microsoft\\Windows\\Notifications")) else { return false };
    let (ok_tx, ok) = channel();
    spawn("notification-watch", move || {
        // SAFETY: the handle lives as long as this thread, which ends with the process.
        unsafe {
            let h = FindFirstChangeNotificationW(&HSTRING::from(dir.as_os_str()), false, FILE_NOTIFY_CHANGE_SIZE | FILE_NOTIFY_CHANGE_LAST_WRITE);
            let _ = ok_tx.send(h.is_ok());
            let Ok(h) = h else { return };
            loop {
                WaitForSingleObject(h, INFINITE);
                if tx.send(Msg::Changed).is_err() || FindNextChangeNotification(h).is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
    });
    ok.recv_timeout(Duration::from_secs(2)).unwrap_or(false)
}

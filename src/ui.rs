use crate::{
    service::{self, Snapshot},
    state::{Action, State},
};
use native_windows_gui as nwg;
use std::{
    cell::RefCell,
    rc::Rc,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
    time::Duration,
};

#[derive(Default)]
struct App {
    window: nwg::Window,
    title: nwg::Label,
    status: nwg::Label,
    startup: nwg::Label,
    hint: nwg::Label,
    start: nwg::Button,
    stop: nwg::Button,
    restart: nwg::Button,
    manual: nwg::Button,
    automatic: nwg::Button,
    hide: nwg::Button,
    icon: nwg::Icon,
    tray: nwg::TrayNotification,
    menu: nwg::Menu,
    menu_open: nwg::MenuItem,
    menu_start: nwg::MenuItem,
    menu_stop: nwg::MenuItem,
    menu_restart: nwg::MenuItem,
    menu_exit: nwg::MenuItem,
    timer: nwg::AnimationTimer,
    snapshot: RefCell<Option<Snapshot>>,
    operation: RefCell<Option<Receiver<Result<(), String>>>>,
}

impl App {
    fn refresh(&self) {
        let next = service::snapshot();
        let busy = self.operation.borrow().is_some();
        let changed = self.snapshot.borrow().as_ref() != Some(&next);
        if changed {
            self.status.set_text(next.state.label());
            self.startup.set_text(&format!("Startup: {}", next.startup));
            let hint = if next.state == State::Missing {
                "Install OpenSSH Server in Windows Optional Features."
            } else if next.state == State::Unknown {
                "Cannot read service status. Check Windows service permissions."
            } else if next.disabled {
                "Select Manual or Automatic before starting SSH."
            } else {
                "Closing this window keeps SSH unchanged."
            };
            self.hint.set_text(hint);
            self.tray
                .set_tip(&format!("SSH Switch: {}", next.state.label()));
        }
        let allowed = |action| {
            !busy && next.state.allows(action) && !(next.disabled && action == Action::Start)
        };
        self.start.set_enabled(allowed(Action::Start));
        self.stop.set_enabled(allowed(Action::Stop));
        self.restart.set_enabled(allowed(Action::Restart));
        self.manual
            .set_enabled(allowed(Action::Manual) && next.startup != "Manual");
        self.automatic
            .set_enabled(allowed(Action::Automatic) && next.startup != "Automatic");
        self.menu_start.set_enabled(allowed(Action::Start));
        self.menu_stop.set_enabled(allowed(Action::Stop));
        self.menu_restart.set_enabled(allowed(Action::Restart));
        self.menu_exit.set_enabled(!busy);
        if busy {
            self.status.set_text("Working... (approve UAC if prompted)");
        } else {
            self.status.set_text(next.state.label());
        }
        *self.snapshot.borrow_mut() = Some(next);
    }

    fn begin(&self, action: Action) {
        if self.operation.borrow().is_some() {
            return;
        }
        let current = service::snapshot();
        if !current.state.allows(action) || (current.disabled && action == Action::Start) {
            self.refresh();
            return;
        }
        let (tx, rx) = mpsc::channel();
        *self.operation.borrow_mut() = Some(rx);
        self.refresh();
        thread::spawn(move || {
            let _ = tx.send(service::execute(action));
        });
    }

    fn tick(&self) {
        let result = self.operation.borrow().as_ref().map(Receiver::try_recv);
        match result {
            Some(Ok(result)) => {
                self.operation.borrow_mut().take();
                self.refresh();
                if let Err(message) = result {
                    nwg::modal_error_message(&self.window, "SSH operation failed", &message);
                }
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.operation.borrow_mut().take();
                self.refresh();
                nwg::modal_error_message(
                    &self.window,
                    "SSH Switch",
                    "Worker stopped unexpectedly.",
                );
            }
            _ => self.refresh(),
        }
    }
}

pub fn run() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family("Segoe UI")?;
    let mut app = App::default();

    nwg::Window::builder()
        .size((400, 256))
        .position((300, 250))
        .title("SSH Switch")
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .build(&mut app.window)?;

    nwg::Label::builder()
        .parent(&app.window)
        .text("Windows OpenSSH Server")
        .position((20, 16))
        .size((360, 24))
        .build(&mut app.title)?;
    nwg::Label::builder()
        .parent(&app.window)
        .text("Reading service status...")
        .position((20, 45))
        .size((360, 24))
        .build(&mut app.status)?;
    nwg::Label::builder()
        .parent(&app.window)
        .position((20, 112))
        .size((360, 23))
        .build(&mut app.startup)?;
    nwg::Label::builder()
        .parent(&app.window)
        .position((20, 181))
        .size((360, 36))
        .build(&mut app.hint)?;

    for (button, text, position, size) in [
        (&mut app.start, "Start", (20, 75), (108, 32)),
        (&mut app.stop, "Stop", (146, 75), (108, 32)),
        (&mut app.restart, "Restart", (272, 75), (108, 32)),
        (&mut app.manual, "Manual", (20, 139), (165, 32)),
        (&mut app.automatic, "Automatic", (215, 139), (165, 32)),
        (&mut app.hide, "Hide to tray", (250, 218), (130, 28)),
    ] {
        nwg::Button::builder()
            .parent(&app.window)
            .text(text)
            .position(position)
            .size(size)
            .build(button)?;
    }

    nwg::Icon::builder()
        .source_system(Some(nwg::OemIcon::Sample))
        .build(&mut app.icon)?;
    nwg::TrayNotification::builder()
        .parent(&app.window)
        .icon(Some(&app.icon))
        .tip(Some("SSH Switch"))
        .build(&mut app.tray)?;
    nwg::Menu::builder()
        .popup(true)
        .parent(&app.window)
        .build(&mut app.menu)?;
    for (item, text) in [
        (&mut app.menu_open, "Open SSH Switch"),
        (&mut app.menu_start, "Start SSH"),
        (&mut app.menu_stop, "Stop SSH"),
        (&mut app.menu_restart, "Restart SSH"),
        (&mut app.menu_exit, "Exit"),
    ] {
        nwg::MenuItem::builder()
            .parent(&app.menu)
            .text(text)
            .build(item)?;
    }
    nwg::AnimationTimer::builder()
        .parent(&app.window)
        .interval(Duration::from_secs(2))
        .active(true)
        .build(&mut app.timer)?;

    let app = Rc::new(app);
    let weak = Rc::downgrade(&app);
    let handler = nwg::full_bind_event_handler(&app.window.handle, move |event, _, handle| {
        let Some(app) = weak.upgrade() else {
            return;
        };
        use nwg::Event as E;
        match event {
            E::OnWindowClose if handle == app.window.handle => app.window.set_visible(false),
            E::OnContextMenu if handle == app.tray.handle => {
                app.refresh();
                let (x, y) = nwg::GlobalCursor::position();
                app.menu.popup(x, y);
            }
            E::OnTimerTick if handle == app.timer.handle => app.tick(),
            E::OnButtonClick | E::OnMenuItemSelected => {
                if handle == app.start.handle || handle == app.menu_start.handle {
                    app.begin(Action::Start);
                } else if handle == app.stop.handle || handle == app.menu_stop.handle {
                    app.begin(Action::Stop);
                } else if handle == app.restart.handle || handle == app.menu_restart.handle {
                    app.begin(Action::Restart);
                } else if handle == app.manual.handle {
                    app.begin(Action::Manual);
                } else if handle == app.automatic.handle {
                    app.begin(Action::Automatic);
                } else if handle == app.hide.handle {
                    app.window.set_visible(false);
                } else if handle == app.menu_open.handle {
                    app.window.set_visible(true);
                    app.refresh();
                } else if handle == app.menu_exit.handle && app.operation.borrow().is_none() {
                    nwg::stop_thread_dispatch();
                }
            }
            _ => {}
        }
    });
    app.refresh();
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    Ok(())
}

use crate::{
    auth::{self, Credentials},
    server::{self, Server, PORT},
};
use native_windows_gui as nwg;
use std::{cell::RefCell, net::Ipv4Addr, rc::Rc, time::Duration};
use zeroize::Zeroizing;

#[derive(Default)]
struct App {
    window: nwg::Window,
    status: nwg::Label,
    username_label: nwg::Label,
    username: nwg::TextInput,
    password_label: nwg::Label,
    password: nwg::TextInput,
    ip_label: nwg::Label,
    ip: nwg::TextInput,
    hint: nwg::Label,
    toggle: nwg::Button,
    copy: nwg::Button,
    icon: nwg::Icon,
    tray: nwg::TrayNotification,
    menu: nwg::Menu,
    menu_open: nwg::MenuItem,
    menu_toggle: nwg::MenuItem,
    menu_exit: nwg::MenuItem,
    timer: nwg::AnimationTimer,
    server: RefCell<Option<Server>>,
    credentials: RefCell<Option<Credentials>>,
}

impl App {
    fn refresh(&self) {
        let server = self.server.borrow();
        let active = server.is_some();
        let stopping = server.as_ref().is_some_and(Server::stopping);
        let (status, button) = if stopping {
            ("Stopping...", "Stopping...")
        } else if active {
            ("SFTP is running", "Stop SFTP")
        } else {
            ("SFTP is stopped", "Start SFTP")
        };
        self.status.set_text(status);
        self.toggle.set_text(button);
        self.toggle.set_enabled(!stopping);
        self.menu_toggle.set_enabled(!stopping);
        self.username.set_enabled(!active);
        self.password.set_enabled(!active);
        self.ip.set_enabled(!active);
        self.copy.set_enabled(active && !stopping);
        self.tray.set_tip(&format!("SSH Switch: {status}"));
    }

    fn begin(&self) -> Result<(), String> {
        let username = self.username.text();
        let password = Zeroizing::new(self.password.text());
        let credentials = if password.is_empty() {
            self.credentials
                .borrow()
                .as_ref()
                .filter(|saved| saved.username == username)
                .cloned()
                .ok_or("Set a password of at least 15 characters.")?
        } else {
            Credentials::new(&username, &password)?
        };
        let ip = self
            .ip
            .text()
            .trim()
            .parse::<Ipv4Addr>()
            .map_err(|_| "Enter a local IPv4 address.")?;
        if !server::permitted(ip) {
            return Err("Use a private LAN IPv4 address.".into());
        }
        let key = auth::host_key()?;
        let fingerprint = key.public_key().fingerprint(russh::keys::HashAlg::Sha256);
        let (mut server, _) = Server::start(ip, PORT, credentials.clone(), key)
            .map_err(|err| format!("Cannot start SFTP: {err}"))?;
        if let Err(err) = auth::save_credentials(&credentials) {
            server.stop();
            return Err(err.to_string());
        }
        *self.credentials.borrow_mut() = Some(credentials);
        self.password.set_text("");
        self.hint.set_text(&format!("Port 2222 | All local drives (your permissions)\nHost key: {fingerprint}\nOnly use on a trusted private network."));
        *self.server.borrow_mut() = Some(server);
        self.refresh();
        Ok(())
    }

    fn toggle(&self) {
        let active = self.server.borrow().is_some();
        if active {
            if let Some(server) = self.server.borrow_mut().as_mut() {
                server.stop();
            }
            self.refresh();
        } else {
            self.start_from_ui();
        }
    }

    fn start_from_ui(&self) {
        if let Err(err) = self.begin() {
            nwg::modal_error_message(&self.window, "SSH Switch", &err);
        }
    }

    fn tick(&self) {
        if self.server.borrow().as_ref().is_some_and(Server::finished) {
            let finished = self.server.borrow_mut().take();
            if let Some(server) = finished {
                if let Err(err) = server.join() {
                    nwg::modal_error_message(&self.window, "SFTP stopped", &err.to_string());
                }
            }
            self.refresh();
        }
    }

    fn copy(&self) {
        let address = format!("sftp://{}@{}:{PORT}", self.username.text(), self.ip.text().trim());
        nwg::Clipboard::set_data_text(&self.window, &address);
    }
}

pub fn run() -> Result<(), nwg::NwgError> {
    nwg::init()?;
    nwg::Font::set_global_family("Segoe UI")?;
    let mut app = App::default();
    let saved = auth::load_credentials();
    let load_error = saved.as_ref().err().map(ToString::to_string);
    let saved = saved.unwrap_or_default();
    let username = saved.as_ref().map_or("files", |saved| saved.username.as_str());
    let ip = server::local_ip().to_string();

    nwg::Window::builder()
        .size((416, 300))
        .position((300, 250))
        .title("SSH Switch")
        .flags(nwg::WindowFlags::WINDOW | nwg::WindowFlags::VISIBLE)
        .build(&mut app.window)?;

    for (label, text, position, size) in [
        (&mut app.status, "SFTP is stopped", (20, 16), (376, 24)),
        (&mut app.username_label, "Username", (20, 56), (90, 24)),
        (&mut app.password_label, "Password", (20, 94), (90, 24)),
        (&mut app.ip_label, "Local IP", (20, 132), (90, 24)),
        (&mut app.hint, "Port 2222  |  All local drives (your permissions)\nPassword: 15+ characters; blank keeps saved password.\nOnly use on a trusted private network.", (20, 172), (376, 67)),
    ] {
        nwg::Label::builder()
            .parent(&app.window)
            .text(text)
            .position(position)
            .size(size)
            .build(label)?;
    }
    for (input, text, y, password) in [
        (&mut app.username, username, 53, None),
        (&mut app.password, "", 91, Some('*')),
        (&mut app.ip, ip.as_str(), 129, None),
    ] {
        nwg::TextInput::builder()
            .parent(&app.window)
            .position((116, y))
            .size((280, 28))
            .text(text)
            .limit(1024)
            .password(password)
            .build(input)?;
    }
    for (button, text, x) in [
        (&mut app.toggle, "Start SFTP", 20),
        (&mut app.copy, "Copy SFTP URL", 212),
    ] {
        nwg::Button::builder()
            .parent(&app.window)
            .text(text)
            .position((x, 248))
            .size((184, 34))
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
        (&mut app.menu_toggle, "Start / Stop SFTP"),
        (&mut app.menu_exit, "Exit"),
    ] {
        nwg::MenuItem::builder()
            .parent(&app.menu)
            .text(text)
            .build(item)?;
    }
    nwg::AnimationTimer::builder()
        .parent(&app.window)
        .interval(Duration::from_millis(250))
        .active(true)
        .build(&mut app.timer)?;
    *app.credentials.borrow_mut() = saved;

    let app = Rc::new(app);
    let weak = Rc::downgrade(&app);
    let handler = nwg::full_bind_event_handler(&app.window.handle, move |event, _, handle| {
        let Some(app) = weak.upgrade() else { return };
        use nwg::Event as E;
        match event {
            E::OnWindowClose if handle == app.window.handle => app.window.set_visible(false),
            E::OnContextMenu if handle == app.tray.handle => {
                let (x, y) = nwg::GlobalCursor::position();
                app.menu.popup(x, y);
            }
            E::OnTimerTick if handle == app.timer.handle => app.tick(),
            E::OnButtonClick | E::OnMenuItemSelected => {
                if handle == app.toggle.handle || handle == app.menu_toggle.handle {
                    app.toggle();
                } else if handle == app.copy.handle {
                    app.copy();
                } else if handle == app.menu_open.handle {
                    app.window.set_visible(true);
                } else if handle == app.menu_exit.handle {
                    if let Some(mut server) = app.server.borrow_mut().take() {
                        server.stop();
                    }
                    nwg::stop_thread_dispatch();
                }
            }
            _ => {}
        }
    });
    app.refresh();
    if let Some(err) = load_error {
        nwg::modal_error_message(&app.window, "Cannot load saved credentials", &err);
    }
    nwg::dispatch_thread_events();
    nwg::unbind_event_handler(&handler);
    Ok(())
}

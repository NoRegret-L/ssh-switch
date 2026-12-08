use crate::{auth::Credentials, filesystem::Filesystem};
use russh::{
    keys::PrivateKey,
    server::{self, Auth, ChannelOpenHandle, Msg, Session},
    Channel, ChannelId, MethodKind, MethodSet,
};
use std::{
    collections::HashMap,
    io,
    net::{Ipv4Addr, Shutdown, SocketAddrV4, TcpListener, UdpSocket},
    sync::Arc,
    thread,
    time::Duration,
};
use tokio::{runtime::Builder, sync::oneshot, task::JoinSet};

pub const PORT: u16 = 2222;
const MAX_CLIENTS: usize = 8;

pub fn local_ip() -> Ipv4Addr {
    let ip = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).and_then(|socket| {
        // UDP connect selects an interface; no network payload is sent.
        socket.connect("192.0.2.1:9")?;
        socket.local_addr()
    });
    match ip {
        Ok(std::net::SocketAddr::V4(addr)) if permitted(*addr.ip()) => *addr.ip(),
        _ => Ipv4Addr::LOCALHOST,
    }
}

pub fn permitted(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_loopback() || ip.is_link_local()
}

pub struct Server {
    stop: Option<oneshot::Sender<()>>,
    thread: Option<thread::JoinHandle<io::Result<()>>>,
}

impl Server {
    pub fn start(
        ip: Ipv4Addr,
        port: u16,
        credentials: Credentials,
        key: PrivateKey,
    ) -> io::Result<(Self, SocketAddrV4)> {
        if !permitted(ip) {
            return Err(io::Error::other("Choose a private LAN IPv4 address."));
        }
        let listener = TcpListener::bind((ip, port))?;
        listener.set_nonblocking(true)?;
        let std::net::SocketAddr::V4(address) = listener.local_addr()? else {
            return Err(io::Error::other("Expected IPv4 listener"));
        };
        let runtime = Builder::new_multi_thread().worker_threads(2).enable_all().build()?;
        let mut methods = MethodSet::empty();
        methods.push(MethodKind::Password);
        let config = Arc::new(server::Config {
            methods,
            keys: vec![key],
            max_auth_attempts: 3,
            ..Default::default()
        });
        let credentials = Arc::new(credentials);
        let (tx, rx) = oneshot::channel();
        let thread = thread::Builder::new().name("sftp-server".into()).spawn(move || {
            let result = runtime.block_on(serve(listener, config, credentials, rx));
            // All SSH and SFTP tasks belong to this runtime. Shutting it down
            // drops all channels, TCP streams, and open file handles.
            runtime.shutdown_timeout(Duration::from_secs(3));
            result
        })?;
        Ok((
            Self {
                stop: Some(tx),
                thread: Some(thread),
            },
            address,
        ))
    }

    pub fn stop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
    }

    pub fn stopping(&self) -> bool {
        self.stop.is_none()
    }

    pub fn finished(&self) -> bool {
        self.thread.as_ref().is_none_or(thread::JoinHandle::is_finished)
    }

    pub fn join(mut self) -> io::Result<()> {
        self.stop();
        match self.thread.take() {
            Some(thread) => thread
                .join()
                .map_err(|_| io::Error::other("SFTP server thread panicked"))?,
            None => Ok(()),
        }
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        self.stop();
    }
}

async fn serve(
    listener: TcpListener,
    config: Arc<server::Config>,
    credentials: Arc<Credentials>,
    mut stop: oneshot::Receiver<()>,
) -> io::Result<()> {
    let listener = tokio::net::TcpListener::from_std(listener)?;
    let mut clients = JoinSet::new();
    let mut sockets = HashMap::new();
    loop {
        tokio::select! {
            biased;
            _ = &mut stop => break,
            result = clients.join_next_with_id(), if !clients.is_empty() => {
                if let Some(result) = result {
                    let id = match result {
                        Ok((id, ())) => id,
                        Err(err) => err.id(),
                    };
                    sockets.remove(&id);
                }
            },
            incoming = listener.accept() => {
                let (socket, remote) = incoming?;
                if clients.len() >= MAX_CLIENTS
                    || !matches!(remote.ip(), std::net::IpAddr::V4(ip) if permitted(ip)) {
                    continue;
                }
                let socket = socket.into_std()?;
                let shutdown = socket.try_clone()?;
                let socket = tokio::net::TcpStream::from_std(socket)?;
                let config = config.clone();
                let credentials = credentials.clone();
                let task = clients.spawn(async move {
                    let handler = SshSession { credentials, channel: None, opened: false };
                    // start_stream keeps session ownership inside our cancellable task.
                    if let Ok(Ok((_handle, session))) = tokio::time::timeout(
                        Duration::from_secs(15), server::start_stream(config, socket, handler)
                    ).await {
                        let _ = session.await;
                    }
                });
                sockets.insert(task.id(), shutdown);
            }
        }
    }
    drop(listener);
    // Explicitly shut down every TCP socket even if a local filesystem
    // operation is still completing on a worker thread.
    for (_, socket) in sockets {
        let _ = socket.shutdown(Shutdown::Both);
    }
    clients.abort_all();
    let _ = tokio::time::timeout(Duration::from_secs(3), async {
        while clients.join_next().await.is_some() {}
    })
    .await;
    Ok(())
}

struct SshSession {
    credentials: Arc<Credentials>,
    channel: Option<Channel<Msg>>,
    opened: bool,
}

impl server::Handler for SshSession {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let credentials = self.credentials.clone();
        let user = user.to_owned();
        let password = zeroize::Zeroizing::new(password.to_owned());
        let verified = tokio::task::spawn_blocking(move || credentials.verify(&user, &password))
            .await
            .unwrap_or(false);
        Ok(if verified {
            Auth::Accept
        } else {
            // Keep password authentication available after a failed attempt.
            // Auth::reject() otherwise removes the method entirely in russh.
            // Config::max_auth_attempts still bounds the number of retries.
            Auth::Reject {
                proceed_with_methods: Some(MethodSet::from(&[MethodKind::Password][..])),
                partial_success: false,
            }
        })
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        if !self.opened {
            self.opened = true;
            self.channel = Some(channel);
            reply.accept().await;
        }
        // Dropping an unused reply rejects the channel.
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        id: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        if name == "sftp" && self.channel.as_ref().is_some_and(|ch| ch.id() == id) {
            if let Some(channel) = self.channel.take() {
                session.channel_success(id)?;
                russh_sftp::server::run(channel.into_stream(), Filesystem::default()).await;
                return Ok(());
            }
        }
        session.channel_failure(id)?;
        Ok(())
    }

    async fn channel_eof(
        &mut self,
        channel: ChannelId,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.close(channel)?;
        Ok(())
    }

    // All other requests (shell, exec, PTY, forwarding) use russh's rejecting
    // defaults. No OS command execution or TCP forwarding is implemented.
}

#[cfg(test)]
mod tests {
    use super::*;
    use russh::{client, keys::{Algorithm, PublicKeyOrCertificate}};
    use russh_sftp::client::SftpSession;
    use russh_sftp::protocol::OpenFlags;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};

    struct TestClient;

    impl client::Handler for TestClient {
        type Error = russh::Error;

        async fn check_server_key(
            &mut self,
            _key: &PublicKeyOrCertificate,
        ) -> Result<bool, Self::Error> {
            // Ephemeral test server bound to loopback only.
            Ok(true)
        }
    }

    #[tokio::test]
    async fn real_sftp_roundtrip() {
        let credentials = Credentials::new("files", "correct horse battery staple").unwrap();
        let key = PrivateKey::random(&mut rand::rng(), Algorithm::Ed25519).unwrap();
        let (server, address) = Server::start(Ipv4Addr::LOCALHOST, 0, credentials, key).unwrap();
        let mut client = client::connect(
            Arc::new(client::Config::default()),
            address,
            TestClient,
        )
        .await
        .unwrap();
        assert!(!client.authenticate_password("files", "incorrect").await.expect("wrong password must return a rejection, not disconnect").success());
        assert!(client.authenticate_password("files", "correct horse battery staple").await.expect("password retry should be accepted by the server").success());
        let channel = client.channel_open_session().await.expect("authenticated session channel");
        channel.request_subsystem(true, "sftp").await.expect("SFTP subsystem request");
        let sftp = SftpSession::new(channel.into_stream()).await.expect("SFTP version negotiation");
        assert_eq!(sftp.canonicalize(".").await.unwrap(), "/");
        let root: Vec<_> = sftp.read_dir("/").await.unwrap().collect();
        assert!(!root.is_empty());
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().to_str().unwrap().replace('\\', "/");
        let path = format!("/{}{}", &path[..1], &path[2..]);
        let old = format!("{path}/test.txt");
        let new = format!("{path}/renamed.txt");
        let mut file = sftp
            .open_with_flags(&old, OpenFlags::CREATE | OpenFlags::WRITE | OpenFlags::EXCLUDE)
            .await
            .unwrap();
        file.write_all(b"ssh-switch").await.unwrap();
        file.shutdown().await.unwrap();
        let mut file = sftp.open(&old).await.unwrap();
        let mut contents = Vec::new();
        file.read_to_end(&mut contents).await.unwrap();
        file.shutdown().await.unwrap();
        assert_eq!(contents, b"ssh-switch");
        sftp.rename(&old, &new).await.unwrap();
        sftp.remove_file(&new).await.unwrap();
        server.join().unwrap();
        let disconnected = tokio::time::timeout(Duration::from_secs(5), sftp.read_dir("/")).await;
        assert!(matches!(disconnected, Ok(Err(_))));
    }
}

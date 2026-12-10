use crate::{App, web};
use axum::extract::ws::{Message, WebSocket};
use nix::{
    fcntl::{FcntlArg, FdFlag, OFlag, fcntl},
    libc,
    pty::{Winsize, openpty},
    unistd::{geteuid, getuid, setsid},
};
use serde::Deserialize;
use std::{
    fs::File,
    io::{self, Read, Write},
    os::fd::AsRawFd,
    path::Path,
    process::Stdio,
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::unix::AsyncFd,
    process::Command,
    time::{interval, sleep, timeout},
};

pub fn available(app: &App) -> bool {
    !getuid().is_root()
        && !geteuid().is_root()
        && app
            .config
            .terminal_shell
            .as_ref()
            .is_some_and(|p| p.is_file())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Size {
    rows: u16,
    cols: u16,
}

fn resize(file: &File, size: Size) {
    if !(2..=240).contains(&size.rows) || !(4..=500).contains(&size.cols) {
        return;
    }
    let size = Winsize {
        ws_row: size.rows,
        ws_col: size.cols,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    // The descriptor is the live PTY master and the structure is valid for TIOCSWINSZ.
    unsafe {
        libc::ioctl(file.as_raw_fd(), libc::TIOCSWINSZ, &size);
    }
}

fn shell(path: &Path) -> io::Result<(AsyncFd<File>, tokio::process::Child)> {
    let size = Winsize {
        ws_row: 28,
        ws_col: 100,
        ws_xpixel: 0,
        ws_ypixel: 0,
    };
    let pty = openpty(Some(&size), None)?;
    for fd in [&pty.master, &pty.slave] {
        fcntl(fd, FcntlArg::F_SETFD(FdFlag::FD_CLOEXEC))?;
    }
    let flags = OFlag::from_bits_truncate(fcntl(&pty.master, FcntlArg::F_GETFL)?);
    fcntl(&pty.master, FcntlArg::F_SETFL(flags | OFlag::O_NONBLOCK))?;
    // AsyncFd owns the File, and its descriptor stays open and unchanged until drop.
    let master = unsafe { AsyncFd::register(File::from(pty.master)) }
        .map_err(|error| error.into_parts().1)?;
    let slave = File::from(pty.slave);
    let mut command = Command::new(path);
    command
        .env_clear()
        .env("TERM", "xterm-256color")
        .env(
            "PATH",
            "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin",
        )
        .stdin(Stdio::from(slave.try_clone()?))
        .stdout(Stdio::from(slave.try_clone()?))
        .stderr(Stdio::from(slave))
        .kill_on_drop(true);
    for key in ["HOME", "USER", "LOGNAME", "LANG", "LC_ALL"] {
        if let Some(value) = std::env::var_os(key) {
            command.env(key, value);
        }
    }
    if let Some(home) = std::env::var_os("HOME")
        && Path::new(&home).is_dir()
    {
        command.current_dir(home);
    } else {
        command.current_dir("/");
    }
    // The child uses its own session and the slave, installed on stdin, as its controlling terminal.
    // Both operations call OS primitives directly before exec.
    unsafe {
        command.pre_exec(|| {
            setsid().map_err(io::Error::from)?;
            if libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY, 0) == -1 {
                return Err(io::Error::last_os_error());
            }
            Ok(())
        });
    }
    Ok((master, command.spawn()?))
}

async fn read(file: &AsyncFd<File>, buf: &mut [u8]) -> io::Result<usize> {
    loop {
        let mut ready = file.readable().await?;
        if let Ok(result) = ready.try_io(|fd| fd.get_ref().read(buf)) {
            return result;
        }
    }
}

async fn write(file: &AsyncFd<File>, mut bytes: &[u8]) -> io::Result<()> {
    while !bytes.is_empty() {
        let mut ready = file.writable().await?;
        if let Ok(result) = ready.try_io(|fd| fd.get_ref().write(bytes)) {
            let size = result?;
            if size == 0 {
                return Err(io::ErrorKind::WriteZero.into());
            }
            bytes = &bytes[size..];
        }
    }
    Ok(())
}

async fn send(socket: &mut WebSocket, message: Message) -> bool {
    matches!(
        timeout(Duration::from_secs(3), socket.send(message)).await,
        Ok(Ok(()))
    )
}

pub async fn run(app: Arc<App>, token: String, mut socket: WebSocket) {
    let Some(path) = &app.config.terminal_shell else {
        return;
    };
    let (master, mut child) = match shell(path) {
        Ok(result) => result,
        Err(error) => {
            send(
                &mut socket,
                Message::Text(format!("Could not start the VPS terminal: {error}").into()),
            )
            .await;
            return;
        }
    };
    let mut output = [0; 8192];
    let mut authorizations = interval(Duration::from_secs(15));
    let idle = sleep(Duration::from_secs(30 * 60));
    tokio::pin!(idle);
    loop {
        tokio::select! {
            result=read(&master,&mut output)=>{
                match result{
                    Ok(n) if n>0=>{
                        if !send(&mut socket,Message::Binary(output[..n].to_vec().into())).await{break;}
                    }
                    _=>break,
                }
            }
            message=socket.recv()=>{
                match message{
                    Some(Ok(Message::Binary(bytes)))=>{
                        if !matches!(timeout(Duration::from_secs(3), write(&master,&bytes)).await,Ok(Ok(()))){break;}
                        idle.as_mut().reset(tokio::time::Instant::now()+Duration::from_secs(30*60));
                    }
                    Some(Ok(Message::Text(text)))=>{
                        if let Ok(size)=serde_json::from_str::<Size>(&text){resize(master.get_ref(),size);}
                    }
                    Some(Ok(Message::Ping(_) | Message::Pong(_)))=>{}
                    _=>break,
                }
            }
            _=authorizations.tick()=>{
                if !matches!(timeout(Duration::from_secs(3),web::session(&app.db,&token)).await,Ok(Ok(true))) {break;}
            }
            _=&mut idle=>{
                send(&mut socket,Message::Text("Terminal closed after 30 minutes without input.".into())).await;
                break;
            }
        }
    }
    drop(master);
    let _ = child.start_kill();
    let _ = timeout(Duration::from_secs(3), child.wait()).await;
    send(&mut socket, Message::Close(None)).await;
}
